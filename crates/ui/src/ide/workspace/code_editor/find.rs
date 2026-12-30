use super::{Document, Key, Language, Reader, Selection, Text, Ui, egui, selection::primary};
use app_tasks::{Executor, Group, Priority};
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Find,
    Line,
}

struct Pending {
    _group: Group,
    rx: mpsc::Receiver<app_editor::Matches>,
}

pub(super) struct Find {
    mode: Mode,
    query: String,
    revision: u64,
    initial: Selection,
    pending: Option<Pending>,
    hits: app_editor::Matches,
    index: usize,
    error: bool,
    fresh: bool,
}

fn field() -> egui::Id {
    egui::Id::unique("code-local-find")
}

impl Reader {
    pub(in crate::ide) fn field_focused(&self, ctx: &egui::Context) -> bool {
        self.find.is_some() && ctx.memory(|m| m.has_focus(field()))
    }

    pub(super) fn open_find(&mut self, mode: Mode, doc: &Document) {
        let range = self.selection.range();
        let query = if mode == Mode::Find && range.len() <= 128 {
            doc.text_range(range)
                .filter(|s| !s.contains(['\r', '\n']))
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.find = Some(Find {
            mode,
            query,
            revision: doc.revision(),
            initial: self.selection,
            pending: None,
            hits: Default::default(),
            index: 0,
            error: false,
            fresh: true,
        });
    }

    pub(super) fn find_bar(&mut self, ui: &mut Ui, lang: Language, doc: &Document) -> bool {
        let focused = self.field_focused(ui.ctx());
        let code = self.id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
        // egui clears keyboard focus at the start of an Escape frame.
        let lost_on_escape = self.find.is_some()
            && ui.input(|i| i.key_pressed(Key::Escape))
            && ui.memory(|m| m.had_focus_last_frame(field()) || self.id.is_some_and(|id| m.had_focus_last_frame(id)));
        let mut escape = false;
        let mut step = None;
        let mut open = None;
        if !self.blocked && (focused || code || lost_on_escape) && !self.composing(ui.ctx()) {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers: m,
                        repeat,
                        ..
                    } = e
                    else {
                        return true;
                    };
                    match key {
                        Key::F | Key::G if primary(*m) && !m.shift => {
                            if !repeat {
                                open = Some(if *key == Key::F { Mode::Find } else { Mode::Line })
                            }
                        }
                        Key::Escape if self.find.is_some() => escape = true,
                        Key::Enter if focused => step = Some(m.shift),
                        _ => return true,
                    }
                    false
                })
            });
        }
        if let Some(mode) = open {
            self.open_find(mode, doc)
        }
        let Some(find) = &mut self.find else { return false };
        let mut close = false;
        let mut reveal = false;
        let line = find.mode == Mode::Line;
        let label = lang.text(if line { Text::EditorGo } else { Text::EditorFind });
        let fresh = std::mem::take(&mut find.fresh);
        if fresh && !self.blocked {
            ui.memory_mut(|m| m.request_focus(field()));
        }
        if find.revision != doc.revision() {
            find.revision = doc.revision();
            find.initial = self.selection;
            find.restart(doc, &self.executor, ui.ctx());
        }
        ui.add_enabled_ui(!self.blocked, |ui| {
            ui.horizontal_wrapped(|ui| {
                let caption = ui.label(label);
                let mut out = egui::TextEdit::singleline(&mut find.query)
                    .id(field())
                    .desired_width(170_f32.min(ui.available_width().max(50.)))
                    .char_limit(4096)
                    .return_key(None)
                    .show(ui);
                egui::Response::clone(&out.response).labelled_by(caption.id);
                if fresh {
                    use egui::text::{CCursor, CCursorRange};
                    out.state.cursor.set_char_range(Some(CCursorRange::two(
                        CCursor::new(0),
                        CCursor::new(find.query.chars().count()),
                    )));
                    out.state.store(ui.ctx(), field());
                }
                if fresh || out.response.changed() {
                    find.restart(doc, &self.executor, ui.ctx());
                }
                if line {
                    if ui.button(lang.text(Text::EditorJump)).clicked() {
                        step = Some(false)
                    }
                    if step.is_some() {
                        match find
                            .query
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=doc.line_count()).contains(n))
                        {
                            Some(n) => {
                                self.selection = Selection::at(doc.line_to_char(n - 1).unwrap());
                                close = true;
                                reveal = true;
                            }
                            None => {
                                find.error = true;
                                out.response.request_focus()
                            }
                        }
                    }
                    if find.error {
                        ui.colored_label(
                            super::Palette::of(ui.ctx()).danger,
                            lang.text_with(Text::EditorLineError, &[("end", &doc.line_count().to_string())]),
                        );
                    }
                } else {
                    if let Some(task) = &find.pending {
                        match task.rx.try_recv() {
                            Ok(hits) => {
                                find.pending = None;
                                find.hits = hits;
                                find.index = find.hits.count_before(find.initial.range().start);
                                if find.index == find.hits.len() {
                                    find.index = 0;
                                }
                                reveal = fresh || focused;
                            }
                            Err(mpsc::TryRecvError::Disconnected) => {
                                find.pending = None;
                                find.error = true;
                            }
                            Err(mpsc::TryRecvError::Empty) => {}
                        }
                    }
                    let count = find.hits.len();
                    for (back, text) in [(true, Text::NotePreviousMatch), (false, Text::NoteNextMatch)] {
                        let button = ui
                            .add_enabled(count > 0, egui::Button::new(if back { "↑" } else { "↓" }))
                            .on_hover_text(lang.text(text));
                        button
                            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, count > 0, lang.text(text)));
                        if button.clicked() {
                            step = Some(back);
                            out.response.request_focus();
                        }
                    }
                    if count > 0 {
                        if let Some(back) = step {
                            find.index = (find.index + if back { count - 1 } else { 1 }) % count;
                            reveal = true;
                        }
                        if reveal {
                            let at = find.hits.position(find.index).unwrap();
                            self.selection = Selection::at(at + find.query.chars().count());
                            self.selection.anchor = at;
                        }
                        ui.label(lang.text_with(
                            Text::EditorMatches,
                            &[
                                ("current", &(find.index + 1).to_string()),
                                ("total", &count.to_string()),
                            ],
                        ));
                    } else if find.error {
                        ui.label(lang.text(Text::EditorSearchError));
                    } else if find.pending.is_none() && !find.query.is_empty() {
                        ui.label(lang.text(Text::EditorNoMatch));
                    }
                }
                let dismiss = ui.button(lang.text(Text::Close));
                if dismiss.clicked() {
                    dismiss.surrender_focus();
                    close = true;
                }
            })
        });
        if escape || close {
            self.find = None;
            self.focus = true;
            ui.memory_mut(|m| m.surrender_focus(field()));
            ui.ctx().request_repaint();
        }
        reveal
    }
}

impl Find {
    fn restart(&mut self, doc: &Document, executor: &Executor, ctx: &egui::Context) {
        self.pending = None;
        self.hits = Default::default();
        self.error = false;
        if self.mode == Mode::Line || self.query.is_empty() {
            return;
        }
        let query = self.query.clone();
        let snap = doc.snapshot();
        let group = executor.group(Priority::Interactive, 1);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        if group
            .submit(move |token| {
                if let Some(hits) = snap.find_literal(&query, || token.cancelled())
                    && !token.cancelled()
                    && tx.send(hits).is_ok()
                {
                    ctx.request_repaint();
                }
            })
            .is_ok()
        {
            self.pending = Some(Pending { _group: group, rx })
        } else {
            self.error = true
        }
    }
}

#[test]
fn stale_search_is_dropped_on_revision_change() {
    let mut docs = app_editor::Session::default();
    docs.open(
        "x".into(),
        app_editor::Buffer::build(["aaa"], false, || false).unwrap(),
        (),
    );
    let d = docs.active_mut().unwrap();
    let mut reader = Reader::default();
    reader.selection.caret = 1;
    reader.open_find(Mode::Find, d);
    let window = crate::test_support::Window::new(crate::MIN_SIZE, 1., 1.);
    window.run(vec![], |ui| {
        reader.find_bar(ui, Language::English, d);
    });
    d.replace(0..3, "x");
    window.run(vec![], |ui| {
        reader.find_bar(ui, Language::English, d);
    });
    let f = reader.find.as_ref().unwrap();
    assert_eq!(f.revision, d.revision());
    assert!(f.hits.is_empty());
}
