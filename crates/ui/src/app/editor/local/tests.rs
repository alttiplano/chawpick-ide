use super::*;
use crate::app::editor::{Buffer, Executor};
use crate::test_support::project_tempdir;
use std::fs;

fn wait(editor: &mut Editor, project: &app_project::Session, done: impl Fn(&Editor) -> bool) {
    let start = Instant::now();
    loop {
        editor.poll(project);
        if done(editor) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn ready(editor: &Editor) -> bool {
    editor
        .local
        .as_ref()
        .is_some_and(|s| !s.restoring() && s.write.is_none())
}

fn project(root: &Path) -> app_project::Session {
    let mut p = app_project::Session::default();
    super::super::tests::load_project(&mut p, root);
    p
}

fn editor(profile: &Path) -> Editor {
    let mut editor = Editor::new(&Executor::default(), || {});
    editor.profile = Some(profile.into());
    editor
}

fn open(editor: &mut Editor, path: &Path) {
    fs::write(path, "abcde").unwrap();
    editor.documents.open(
        path.into(),
        Buffer::build(["abcde"], false, || false).unwrap(),
        app_project::inspect(path).unwrap().unwrap(),
    );
}

#[test]
fn reopening_a_project_keeps_the_workspace_blank_until_the_first_tab_is_ready() {
    use crate::{ide::Ide, test_support::Window};
    use app_i18n::Language;

    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let path = root.join("sample.rs");
    fs::write(&path, "fn main() {}").unwrap();
    Store::new(&profile, root)
        .save_layout(Layout {
            tabs: vec![Tab {
                path: path.into_os_string(),
                view: View::default(),
            }],
            active: 0,
        })
        .unwrap();
    let project = project(root);
    let mut editor = editor(&profile);
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut ide = Ide::default();
    let mut draw = |editor: &mut Editor, ready: bool| {
        let widgets = window.frame(vec![], |ui| {
            ide.show_workspace(ui, Language::English, &project, editor.view(14));
        });
        let shown = |key| widgets.iter().any(|w| w.text == Language::English.text(key));
        assert!(!shown(Text::NoFileOpen));
        assert!(!shown(Text::ReadingFile));
        assert_eq!(shown(Text::CodeEditor), ready);
    };
    wait(&mut editor, &project, |e| !e.pending.is_empty());
    draw(&mut editor, false);
    wait(&mut editor, &project, ready);
    draw(&mut editor, true);
}

#[test]
fn offline_reopen_reads_active_first_preserves_order_and_skips_missing_files() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let mut first = editor(&profile);
    wait(&mut first, &project, ready);
    assert!(first.documents.active().is_none());
    for (name, order) in [("b", 0), ("missing", 2), ("a", 1)] {
        open(&mut first, &root.join(name));
        first.documents.active().unwrap().set_order(order);
    }
    first.documents.active_mut().unwrap().set_view(View {
        caret: 5,
        anchor: 1,
        offset: [11., 52.],
    });
    first.checkpoint(&egui::Context::default(), true);
    wait(&mut first, &project, ready);
    drop(first);
    fs::write(root.join("a"), "ab").unwrap();
    fs::remove_file(root.join("missing")).unwrap();
    let mut second = editor(&profile);
    wait(&mut second, &project, |e| e.documents.active().is_some());
    assert_eq!(second.documents.iter().len(), 1);
    assert_eq!(second.documents.active().unwrap().path(), root.join("a"));
    wait(&mut second, &project, ready);
    assert_eq!(second.documents.iter().len(), 2);
    let doc = second.documents.active().unwrap();
    assert_eq!(doc.order(), 1);
    assert_eq!(doc.view().caret, 2);
    assert_eq!(doc.view().anchor, 1);
    assert_eq!(doc.view().offset, [11., 52.]);
    assert!(second.failed.is_none());
}

use crate::{app::editor::Exit, ide::ProjectAction};
use app_i18n::Text;

fn offered(editor: &Editor) -> bool {
    editor.local.as_ref().is_some_and(|s| s.offer)
}

#[test]
fn approved_window_close_does_not_restore_tabs_or_cancel_the_native_close() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let window = crate::test_support::Window::new(crate::INITIAL_SIZE, 1., 1.);
    let ctx = window.context();
    let mut e = editor(&profile);
    wait(&mut e, &project, ready);
    open(&mut e, &root.join("file"));
    let id = e.documents.active().unwrap().id();
    assert!(e.intercept_close(false));
    e.request_exit(Exit::Window);
    e.checkpoint(ctx, false);
    assert!(e.decide(Text::EditorWaiting).is_none());
    wait(&mut e, &project, ready);
    let output = window.run(vec![], |ui| {
        if let Some(Exit::Window) = e.dialogs(ui.ctx(), app_i18n::Language::English) {
            e.finish_window_close(ui.ctx());
        }
    });
    assert_eq!(output.commands, [egui::ViewportCommand::Close]);

    // The native Close command returns as an input event on a later frame.
    for _ in 0..3 {
        e.poll(&project);
        e.checkpoint(ctx, false);
        assert!(!e.intercept_close(false));
        assert!(!e.restoring_tabs());
        assert_eq!(e.documents.active().unwrap().id(), id);
        assert!(e.view(14).blocked);
    }
    drop(e);
    let mut next = editor(&profile);
    wait(&mut next, &project, ready);
    assert_eq!(next.documents.active().unwrap().path(), root.join("file"));
    assert!(!next.view(14).blocked);
}

#[test]
fn cancelling_window_close_keeps_edits_and_final_discard_cannot_recreate_drafts() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let ctx = egui::Context::default();
    let mut e = editor(&profile);
    wait(&mut e, &project, ready);
    let file = root.join("file");
    open(&mut e, &file);
    e.documents.active_mut().unwrap().replace(0..0, "edit");
    e.request_exit(Exit::Window);
    assert!(e.decide(Text::Cancel).is_none());
    assert!(e.intercept_close(false));
    assert!(!e.view(14).blocked);
    e.checkpoint(&ctx, true);
    wait(&mut e, &project, ready);

    e.request_exit(Exit::Window);
    assert!(e.decide(Text::EditorDiscard).is_none());
    e.checkpoint(&ctx, false);
    assert!(e.intercept_close(false));
    wait(&mut e, &project, ready);
    assert!(matches!(e.decide(Text::EditorWaiting), Some(Exit::Window)));
    e.finish_window_close(&ctx);
    assert!(!e.intercept_close(false));
    e.checkpoint(&ctx, true);
    assert!(ready(&e));
    assert!(Store::new(&profile, root).drafts::<FileVersion>().unwrap().is_empty());
    assert_eq!(fs::read(file).unwrap(), b"abcde");
}

#[test]
fn crash_recovers_only_the_last_generation_after_consent_and_leaves_disk_and_other_profile_intact() {
    let dir = project_tempdir();
    let root = dir.path();
    let file = root.join("file");
    let profile = root.join("one");
    let project = project(root);
    let ctx = egui::Context::default();
    let mut first = editor(&profile);
    wait(&mut first, &project, ready);
    open(&mut first, &file);
    first.documents.active_mut().unwrap().replace(0..0, "draft");
    first.checkpoint(&ctx, true);
    wait(&mut first, &project, ready);
    first.documents.active_mut().unwrap().replace(0..0, "lost");
    first.checkpoint(&ctx, false);
    assert!(first.local.as_ref().unwrap().due.is_some());
    drop(first);
    assert_eq!(fs::read(&file).unwrap(), b"abcde");
    fs::write(&file, "external").unwrap();
    let mut other = editor(&root.join("two"));
    wait(&mut other, &project, ready);
    assert_eq!(other.documents.iter().len(), 0);
    assert!(!root.join("two").exists());
    let mut cancelled = editor(&profile);
    wait(&mut cancelled, &project, offered);
    assert!(cancelled.documents.active().is_none());
    assert!(matches!(
        cancelled.resolve_recovery(Text::Cancel),
        Some(Exit::Project(ProjectAction::Close))
    ));
    drop(cancelled);
    let mut next = editor(&profile);
    wait(&mut next, &project, offered);
    next.resolve_recovery(Text::EditorRecover);
    wait(&mut next, &project, ready);
    let doc = next.documents.active().unwrap();
    assert!(!doc.is_saved());
    assert_eq!(doc.snapshot().blocks().collect::<String>(), "draftabcde");
    next.save_active(false);
    wait(&mut next, &project, |e| e.save_prompt());
    assert_eq!(fs::read(&file).unwrap(), b"external");
    assert!(!root.join("two").exists());
}

#[test]
fn older_save_keeps_the_newer_draft_and_cleanup_waits_for_the_writer() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let mut e = editor(&profile);
    let store = Store::new(&profile, root);
    let ctx = egui::Context::default();
    wait(&mut e, &project, ready);
    open(&mut e, &root.join("file"));
    e.documents.active_mut().unwrap().replace(0..0, "1");
    e.save_active(false);
    e.documents.active_mut().unwrap().replace(0..0, "2");
    wait(&mut e, &project, |e| !e.saving());
    e.checkpoint(&ctx, true);
    wait(&mut e, &project, ready);
    let (doc, version) = store.drafts::<FileVersion>().unwrap().pop().unwrap();
    assert_eq!(doc.snapshot().blocks().collect::<String>(), "21abcde");
    assert!(Some(&version) == e.documents.disk_version());
    e.documents.active_mut().unwrap().replace(0..0, "3");
    e.checkpoint(&ctx, true);
    e.save_active(false);
    wait(&mut e, &project, |e| ready(e) && !e.saving());
    e.checkpoint(&ctx, true);
    wait(&mut e, &project, ready);
    assert!(store.drafts::<FileVersion>().unwrap().is_empty());
    assert_eq!(fs::read(root.join("file")).unwrap(), b"321abcde");
}

#[test]
fn internal_reopen_keeps_edits_and_expiration_persists_without_touching_disk() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let mut e = editor(&profile);
    wait(&mut e, &project, ready);
    open(&mut e, &root.join("file"));
    e.documents.active_mut().unwrap().replace(0..0, "a");
    assert!(!e.intercept_close(true));
    assert!(e.intercept_close(false));
    e.request_exit(Exit::Window);
    e.request_exit(Exit::Expired);
    e.checkpoint(&egui::Context::default(), false);
    assert!(e.decide(Text::EditorDiscard).is_none());
    wait(&mut e, &project, ready);
    assert!(matches!(e.decide(Text::EditorWaiting), Some(Exit::Expired)));
    e.clear();
    assert_eq!(fs::read(root.join("file")).unwrap(), b"abcde");
    let mut next = editor(&profile);
    wait(&mut next, &project, offered);
    next.resolve_recovery(Text::EditorDiscard);
    wait(&mut next, &project, ready);
    next.checkpoint(&egui::Context::default(), true);
    wait(&mut next, &project, ready);
    assert!(Store::new(&profile, root).drafts::<FileVersion>().unwrap().is_empty());
}

#[test]
fn discarding_one_tab_retains_the_other_draft_and_restart_waits_for_cleanup() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let mut e = editor(&profile);
    let store = Store::new(&profile, root);
    let ctx = egui::Context::default();
    wait(&mut e, &project, ready);
    for file in ["a", "b"] {
        open(&mut e, &root.join(file));
        e.documents.active_mut().unwrap().replace(0..0, "!");
    }
    let id = e.documents.active().unwrap().id();
    e.checkpoint(&ctx, true);
    e.request_exit(Exit::Project(ProjectAction::CloseTab(id, None)));
    assert!(e.decide(Text::EditorDiscard).is_none());
    wait(&mut e, &project, ready);
    assert!(e.local_pending());
    e.checkpoint(&ctx, false);
    wait(&mut e, &project, ready);
    assert!(matches!(e.decide(Text::EditorWaiting), Some(Exit::Project(_))));
    e.close(id, None);
    let d = store.drafts::<FileVersion>().unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].0.path(), root.join("a"));
    e.request_exit(Exit::Restart);
    assert!(e.decide(Text::EditorDiscard).is_none());
    e.checkpoint(&ctx, false);
    assert!(e.protected());
    assert!(e.decide(Text::EditorWaiting).is_none());
    wait(&mut e, &project, ready);
    assert!(matches!(e.decide(Text::EditorWaiting), Some(Exit::Restart)));
    assert!(store.drafts::<FileVersion>().unwrap().is_empty());
    assert_eq!(store.layout().unwrap().tabs.len(), 1);
}

#[test]
fn storage_failure_blocks_restart_and_can_be_retried() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("blocked");
    let project = project(root);
    let mut e = editor(&profile);
    let ctx = egui::Context::default();
    wait(&mut e, &project, ready);
    open(&mut e, &root.join("file"));
    fs::write(&profile, "occupied").unwrap();
    e.request_exit(Exit::Restart);
    e.checkpoint(&ctx, false);
    wait(&mut e, &project, ready);
    assert!(e.storage_failed());
    assert!(e.protected());
    assert!(e.decide(Text::EditorWaiting).is_none());
    assert!(matches!(e.resolve_recovery(Text::Cancel), Some(Exit::CancelRestart)));
    fs::remove_file(&profile).unwrap();
    e.request_exit(Exit::Window);
    e.resolve_recovery(Text::TryAgain);
    e.checkpoint(&ctx, false);
    wait(&mut e, &project, ready);
    assert!(!e.storage_failed());
    assert!(matches!(e.decide(Text::EditorWaiting), Some(Exit::Window)));
}

#[test]
fn explicit_open_during_restore_keeps_the_saved_selection_and_tab_order() {
    let dir = project_tempdir();
    let root = dir.path();
    let project = project(root);
    let mut e = editor(&root.join("profile"));
    wait(&mut e, &project, ready);
    let path = root.join("queued");
    fs::write(&path, "text").unwrap();
    let view = View {
        caret: 1,
        anchor: 4,
        offset: [0., 2.],
    };
    e.local.as_mut().unwrap().queue.push_back((
        3,
        Tab {
            path: path.clone().into_os_string(),
            view,
        },
    ));
    e.open(FileRequest::at(e.project.unwrap(), path).unwrap(), OpenMode::Pin);
    wait(&mut e, &project, ready);
    let doc = e.documents.active().unwrap();
    assert!(doc.view() == view);
    assert_eq!(doc.order(), 3);
    assert_eq!(e.documents.iter().len(), 1);
}

#[test]
fn recovery_dialog_keeps_drafts_on_escape_and_recovers_by_pointer_after_resize() {
    use crate::test_support::{Window, find, press};
    use app_i18n::Language;
    use app_window::test_support::pointer;
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let path = root.join("file");
    let project = project(root);
    let mut first = editor(&profile);
    wait(&mut first, &project, ready);
    open(&mut first, &path);
    first.documents.active_mut().unwrap().replace(0..0, "!");
    first.checkpoint(&egui::Context::default(), true);
    wait(&mut first, &project, ready);
    drop(first);
    for (theme, scale) in [(egui::Theme::Light, 1.), (egui::Theme::Dark, 2.)] {
        for language in Language::ALL {
            let mut window = Window::new(crate::INITIAL_SIZE * scale, scale, 1.);
            window.set_theme(theme);
            app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
            let mut e = editor(&profile);
            wait(&mut e, &project, offered);
            let draw = |window: &Window, e: &mut Editor, events| {
                let mut exit = None;
                let widgets = window.frame(events, |ui| {
                    exit = exit.take().or_else(|| e.dialogs(ui.ctx(), language));
                });
                (widgets, exit)
            };
            draw(&window, &mut e, vec![]);
            draw(&window, &mut e, vec![]);
            let (_, exit) = draw(&window, &mut e, press(egui::Key::Escape));
            assert!(matches!(exit, Some(Exit::Project(ProjectAction::Close))));
            e.clear();
            wait(&mut e, &project, offered);
            window.resize(crate::MIN_SIZE * scale, scale, 1.);
            draw(&window, &mut e, vec![]);
            let (buttons, _) = draw(&window, &mut e, vec![]);
            for key in [Text::EditorRecover, Text::EditorDiscard, Text::Cancel] {
                assert!(window.screen().contains_rect(find(&buttons, language.text(key)).rect));
            }
            let pos = find(&buttons, language.text(Text::EditorRecover)).rect.center();
            draw(&window, &mut e, pointer(pos, Some(true)));
            draw(&window, &mut e, pointer(pos, Some(false)));
            assert!(!offered(&e));
            wait(&mut e, &project, ready);
            assert_eq!(
                e.documents.active().unwrap().snapshot().blocks().collect::<String>(),
                "!abcde"
            );
            assert_eq!(fs::read(&path).unwrap(), b"abcde");
        }
    }
}

#[test]
fn queued_saves_tab_switch_and_move_preserve_the_offline_recovery_boundary() {
    let dir = project_tempdir();
    let root = dir.path().join("workspace");
    let profile = dir.path().join("first");
    fs::create_dir(&root).unwrap();
    let original = root.join("first.rs");
    let other = root.join("second.rs");
    let moved = root.join("renamed.rs");
    fs::write(&original, "中\r\n").unwrap();
    fs::write(&other, "other").unwrap();
    let project = project(&root);
    let mut e = editor(&profile);
    wait(&mut e, &project, ready);
    let tree = project.tree().unwrap();
    let request = |p: &Path| tree.file_request(tree.find_path(p).unwrap()).unwrap();
    e.open(request(&original), OpenMode::Pin);
    wait(&mut e, &project, |e| e.pending.is_empty());
    let first = e.documents.active().unwrap().id();
    e.documents.active_mut().unwrap().replace(0..0, "1");
    e.save_active(false);
    e.documents.active_mut().unwrap().replace(0..0, "2");
    e.save_active(false);
    e.open(request(&other), OpenMode::Pin);
    wait(&mut e, &project, |e| e.pending.is_empty() && !e.saving());
    let second = e.documents.active().unwrap().id();
    assert_ne!(first, second);
    assert_eq!(fs::read_to_string(&original).unwrap(), "21中\r\n");
    e.activate(first, false);
    e.documents.active_mut().unwrap().replace(0..0, "draft");
    fs::rename(&original, &moved).unwrap();
    e.moved(&original, &moved);
    e.close(second, None);
    e.checkpoint(&egui::Context::default(), true);
    wait(&mut e, &project, ready);
    drop(e);
    fs::write(&moved, "external").unwrap();
    let mut isolated = editor(&dir.path().join("second"));
    wait(&mut isolated, &project, ready);
    assert!(isolated.documents.active().is_none());
    let mut reopened = editor(&profile);
    wait(&mut reopened, &project, offered);
    reopened.resolve_recovery(Text::EditorRecover);
    wait(&mut reopened, &project, ready);
    assert_eq!(reopened.documents.iter().len(), 1);
    let doc = reopened.documents.active().unwrap();
    assert_eq!(doc.path(), moved);
    assert_eq!(doc.snapshot().blocks().collect::<String>(), "draft21中\r\n");
    reopened.save_active(false);
    wait(&mut reopened, &project, |e| e.save_prompt());
    assert_eq!(fs::read_to_string(&moved).unwrap(), "external");
    assert_eq!(fs::read_to_string(other).unwrap(), "other");
    assert!(!original.exists());
}

#[test]
fn manual_restart_can_cancel_then_save_and_restore_the_active_tab() {
    let dir = project_tempdir();
    let root = dir.path();
    let profile = root.join("profile");
    let project = project(root);
    let mut first = editor(&profile);
    let ctx = egui::Context::default();
    wait(&mut first, &project, ready);
    let path = root.join("example.rs");
    open(&mut first, &path);
    first.documents.active_mut().unwrap().replace(0..0, "!");
    first.request_exit(Exit::ManualRestart);
    assert!(first.decide(Text::Cancel).is_none());
    assert!(first.closing.is_none() && first.protected());
    assert_eq!(fs::read_to_string(&path).unwrap(), "abcde");
    first.request_exit(Exit::ManualRestart);
    assert!(first.decide(Text::EditorSave).is_none());
    wait(&mut first, &project, |e| !e.saving());
    first.checkpoint(&ctx, false);
    assert!(first.decide(Text::EditorWaiting).is_none());
    wait(&mut first, &project, ready);
    assert!(matches!(first.decide(Text::EditorWaiting), Some(Exit::ManualRestart)));
    drop(first);
    let mut reopened = editor(&profile);
    wait(&mut reopened, &project, ready);
    let doc = reopened.documents.active().unwrap();
    assert_eq!(doc.path(), path);
    assert_eq!(doc.text_range(0..doc.char_count()).unwrap(), "!abcde");
    assert!(doc.is_saved());
}
