use super::*;
use crate::test_support::{Window, find, press};
use app_window::test_support::pointer;

#[test]
fn editor_dialogs_fit_and_route_actions_in_both_themes() {
    let path = Path::new("src/components/example/long_directory_name_for_the_dialog/sample.rs");
    for (theme, scale) in [(egui::Theme::Dark, 2.), (egui::Theme::Light, 1.)] {
        let mut window = Window::new(crate::INITIAL_SIZE * scale, scale, 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
        for lang in Language::ALL {
            for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
                window.resize(size * scale, scale, 1.);
                for dialog in [
                    Dialog::Save {
                        path,
                        duplicate: size == crate::MIN_SIZE,
                    },
                    Dialog::Waiting,
                    Dialog::Replace(path),
                    Dialog::SaveFailed(path, Text::EditorFailed),
                    Dialog::SaveFailed(path, Text::EditorUnsafe),
                    Dialog::SaveFailed(path, Text::EditorCollision),
                    Dialog::SaveFailed(path, Text::EditorChanged),
                    Dialog::Changed(path),
                    Dialog::Unavailable(path),
                    Dialog::Recover(3),
                    Dialog::RecoveryFailed,
                    Dialog::LocalFailed,
                ] {
                    check_dialog(&window, lang, dialog);
                }
            }
        }
    }
}

fn check_dialog(window: &Window, lang: Language, dialog: Dialog<'_>) {
    let draw = |events| {
        let mut choice = None;
        let out = window.run(events, |ui| {
            choice = choice.or_else(|| dialog.show(ui.ctx(), lang));
        });
        (out, choice)
    };
    draw(vec![]);
    draw(vec![]);
    let out = draw(vec![]).0;
    let title = lang.text_with(dialog.message(), &[("name", "sample.rs"), ("count", "3")]);
    assert!(window.screen().contains_rect(find(&out.widgets, &title).rect));
    if let Dialog::Save { path, duplicate: true } | Dialog::Changed(path) | Dialog::Unavailable(path) = dialog {
        find(&out.widgets, path.to_str().unwrap());
    }
    assert_eq!(
        out.widgets.iter().any(|w| w.text == lang.text(Text::EditorReload)),
        matches!(dialog, Dialog::Changed(_)),
    );
    let mut right = 0.;
    for &key in dialog.actions() {
        let rect = find(&out.widgets, lang.text(key)).rect;
        assert!(
            window.screen().contains_rect(rect) && rect.left() > right,
            "{key:?} {rect:?}"
        );
        assert!(rect.height() >= theme::BUTTON_HEIGHT);
        right = rect.right();
        let pos = rect.center();
        assert_eq!(draw(pointer(pos, None)).0.cursor, egui::CursorIcon::PointingHand);
        draw(pointer(pos, Some(true)));
        assert_eq!(draw(pointer(pos, Some(false))).1, Some(key));
        assert!(window.context().memory(|m| m.focused().is_none()));
    }
    draw(press(egui::Key::Tab));
    assert!(window.context().memory(|m| m.focused().is_some()));
    assert_eq!(draw(press(egui::Key::Escape)).1, Some(Text::Cancel));
}
