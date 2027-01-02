use super::*;
use crate::test_support::{Output, Window, find, press};
use app_window::test_support::pointer;
use egui::{Event, Theme};

fn outlined(out: &Output, rect: egui::Rect) -> bool {
    out.shapes
        .iter()
        .any(|item| matches!(&item.shape, egui::Shape::Rect(r) if rect.contains_rect(r.rect) && !r.stroke.is_empty()))
}

struct Harness {
    window: Window,
    menu: Menu,
    language: Language,
    updates: bool,
    panel_sizes: app_preferences::PanelSizes,
    explorer_side: ExplorerSide,
    action: Option<Clicked>,
}

impl Harness {
    fn new(language: Language) -> Self {
        Self {
            window: Window::new(crate::MIN_SIZE, 1., 1.),
            menu: Menu::default(),
            language,
            updates: true,
            panel_sizes: Default::default(),
            explorer_side: ExplorerSide::default(),
            action: None,
        }
    }

    fn draw(&mut self, events: Vec<Event>) -> Output {
        self.window.run(events, |ui| {
            egui::Panel::top("test_bar").exact_size(32.).show(ui, |ui| {
                self.menu.button(ui, pos2(92., 16.), self.language);
            });
            if let Some(action) = self.menu.overlay(
                ui,
                self.language,
                self.updates,
                false,
                MenuSelection {
                    panel_sizes: self.panel_sizes,
                    voice: Some("en-2"),
                    explorer_side: self.explorer_side,
                },
                MotionPreference::Reduced,
            ) {
                self.action = Some(action);
            }
        })
    }

    fn click(&mut self, pos: Pos2) {
        self.draw(pointer(pos, Some(true)));
        self.draw(pointer(pos, Some(false)));
    }

    fn open(&mut self) -> Output {
        self.draw(vec![]);
        self.click(pos2(92., 16.));
        self.draw(vec![])
    }
}

#[test]
fn menu_fits_and_only_exposes_available_updates() {
    for language in Language::ALL {
        for theme in [Theme::Dark, Theme::Light] {
            for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
                let mut h = Harness::new(language);
                h.window.resize(size * scale, scale, 1.);
                h.window.set_theme(theme);
                let out = h.open();
                let reset = find(&out.widgets, language.text(Text::ResetPanelSizes)).rect;
                let icon = egui::Rect::from_center_size(reset.left_center() + vec2(15., 0.), vec2(16., 16.));
                let panels = out.shapes.iter().filter(|item| {
                    matches!(&item.shape, egui::Shape::Rect(r) if icon.contains_rect(r.rect) && !r.stroke.is_empty())
                });
                assert_eq!(panels.count(), 3);
                for text in [
                    Text::AccentColor,
                    Text::MenuAgents,
                    Text::SetupLanguage,
                    Text::ResetPanelSizes,
                    Text::CheckForUpdates,
                ] {
                    assert!(
                        h.window
                            .screen()
                            .contains_rect(find(&out.widgets, language.text(text)).rect)
                    );
                }
                let agents = find(&out.widgets, language.text(Text::MenuAgents)).rect;
                assert!(agents.top() > find(&out.widgets, language.text(Text::AccentColor)).rect.bottom());
                assert!(agents.bottom() < find(&out.widgets, language.text(Text::LanguageAndVoice)).rect.top());
                assert!(
                    h.window
                        .screen()
                        .contains_rect(find(&out.widgets, &about::title(language)).rect)
                );
                let theme_key = if theme == Theme::Dark {
                    Text::DarkTheme
                } else {
                    Text::LightTheme
                };
                let button = find(&out.widgets, language.text(theme_key)).rect;
                let label = find(&out.widgets, language.text(Text::AccentColor)).rect;
                let first = find(&out.widgets, language.text(Text::AccentOrange)).rect;
                let last = find(&out.widgets, language.text(Text::AccentFuchsia)).rect;
                assert!(label.right() <= first.left() && last.right() <= button.right());
                assert_eq!(first.center().y, last.center().y);
                let side = find(&out.widgets, language.text(Text::AgentsLeft)).rect;
                assert_eq!(side.right(), button.right());
                assert_eq!(side.height(), button.height());
                let icons = &h.menu.icons;
                let theme_icon = match theme {
                    Theme::Dark => &icons.moon,
                    Theme::Light => &icons.sun,
                };
                for (rect, texture) in [(button, theme_icon), (side, &icons.agents_left)] {
                    let icon = texture.as_ref().unwrap().id();
                    assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                        egui::Shape::Mesh(mesh) if mesh.texture_id == icon && rect.contains_rect(mesh.calc_bounds()))));
                }
                let hover = h.draw(pointer(button.center(), None));
                assert!(hover.shapes.iter().any(|item| matches!(&item.shape,
                    egui::Shape::Rect(r) if r.rect == button && r.corner_radius.nw > 0)));
                h.click(button.right_center() - vec2(16., 0.));
                assert!(matches!(
                    (theme, h.action.take()),
                    (Theme::Dark, Some(Clicked::SetTheme(ThemeChoice::Light)))
                        | (Theme::Light, Some(Clicked::SetTheme(ThemeChoice::Dark)))
                ));
                assert!(h.menu.open);
                h.click(find(&out.widgets, language.text(Text::SetupLanguage)).rect.center());
                assert!(h.menu.open && h.action.is_none());
                h.updates = false;
                assert!(
                    !h.draw(vec![])
                        .widgets
                        .iter()
                        .any(|w| w.text == language.text(Text::CheckForUpdates))
                );
            }
        }
    }
}

#[test]
fn only_the_agents_side_value_switches_panels_and_keeps_the_menu_open() {
    for language in Language::ALL {
        let mut h = Harness::new(language);
        let mut out = h.open();
        let label = find(&out.widgets, language.text(Text::MenuAgents)).rect;
        for (value, hint, next) in [
            (Text::AgentsLeft, Text::MoveAgentsRight, ExplorerSide::Left),
            (Text::AgentsRight, Text::MoveAgentsLeft, ExplorerSide::Right),
        ] {
            let button = find(&out.widgets, language.text(value));
            assert_eq!(button.description.as_deref(), Some(language.text(hint)));
            let rect = button.rect;
            h.click(label.center());
            h.click(label.right_center().lerp(rect.left_center(), 0.5));
            assert!(h.action.is_none() && h.menu.is_open());
            let hover = h.draw(pointer(rect.center(), None));
            assert!(hover.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Rect(r) if r.rect == rect && r.corner_radius.nw > 0)));
            h.click(rect.right_center() - vec2(16., 0.));
            assert!(matches!(h.action.take(), Some(Clicked::SetExplorerSide(side)) if side == next));
            h.explorer_side = next;
            out = h.draw(vec![]);
            let (side, icon) = match next {
                ExplorerSide::Left => (Text::AgentsRight, &h.menu.icons.agents_right),
                ExplorerSide::Right => (Text::AgentsLeft, &h.menu.icons.agents_left),
            };
            let target = find(&out.widgets, language.text(side)).rect;
            let id = icon.as_ref().unwrap().id();
            assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Mesh(mesh) if mesh.texture_id == id && target.contains_rect(mesh.calc_bounds()))));
            assert!(h.menu.is_open());
            assert!(!outlined(&out, rect));
        }
        let trigger = find(&out.widgets, language.text(Text::QuickMenu)).rect;
        h.click(pos2(450., 310.));
        assert!(!h.menu.is_open());
        assert!(!outlined(&h.draw(vec![]), trigger));
    }
}

#[test]
fn keyboard_switches_agents_side_and_continues_to_language() {
    let mut h = Harness::new(Language::English);
    h.draw(vec![]);
    h.draw(press(Key::Tab));
    h.draw(press(Key::Enter));
    h.draw(vec![]);
    for _ in 0..5 {
        h.draw(press(Key::ArrowDown));
    }
    let out = h.draw(vec![]);
    find(&out.widgets, "Agents");
    assert!(outlined(&out, find(&out.widgets, "Left").rect));
    h.draw(press(Key::Enter));
    assert!(matches!(
        h.action.take(),
        Some(Clicked::SetExplorerSide(ExplorerSide::Left))
    ));
    h.explorer_side = ExplorerSide::Left;
    h.draw(press(Key::Space));
    assert!(matches!(
        h.action.take(),
        Some(Clicked::SetExplorerSide(ExplorerSide::Right))
    ));
    h.draw(press(Key::ArrowDown));
    h.draw(press(Key::Enter));
    assert!(h.menu.picker.is_open());
}

#[test]
fn each_accent_closes_the_menu_without_focusing_the_trigger() {
    let mut h = Harness::new(Language::English);
    for (label, expected) in [
        (Text::AccentOrange, AccentChoice::Orange),
        (Text::AccentGreen, AccentChoice::Green),
        (Text::AccentBlue, AccentChoice::Blue),
        (Text::AccentFuchsia, AccentChoice::Fuchsia),
    ] {
        crate::app::accent(expected).apply(h.window.context());
        let out = h.open();
        let trigger = find(&out.widgets, h.language.text(Text::QuickMenu)).rect;
        let orange = find(&out.widgets, h.language.text(Text::AccentOrange)).rect;
        let green = find(&out.widgets, h.language.text(Text::AccentGreen)).rect;
        let blue = find(&out.widgets, h.language.text(Text::AccentBlue)).rect;
        let fuchsia = find(&out.widgets, h.language.text(Text::AccentFuchsia)).rect;
        assert!(orange.right() < green.left() && green.right() < blue.left() && blue.right() < fuchsia.left());
        let selected = find(&out.widgets, h.language.text(label)).rect;
        for rect in [orange, green, blue, fuchsia] {
            let checked = out.shapes.iter().any(|item| {
                matches!(&item.shape,
                egui::Shape::Path(path) if path.points.len() == 3 && path.points.iter().all(|p| rect.contains(*p)))
            });
            assert_eq!(checked, rect == selected);
        }
        h.click(selected.center());
        assert!(matches!(h.action.take(), Some(Clicked::SetAccent(choice)) if choice == expected));
        assert!(!h.menu.open);
        assert!(!outlined(&h.draw(vec![]), trigger));
    }
}

#[test]
fn update_closes_the_menu_and_escape_restores_focus() {
    let mut h = Harness::new(Language::English);
    let out = h.open();
    let trigger = find(&out.widgets, h.language.text(Text::QuickMenu)).rect;
    h.click(find(&out.widgets, "Check for updates").rect.center());
    assert!(matches!(h.action.take(), Some(Clicked::CheckForUpdates)));
    assert!(!h.menu.open);
    assert!(!outlined(&h.draw(vec![]), trigger));
    h.draw(press(Key::Enter));
    assert!(h.menu.open);
    h.draw(press(Key::Escape));
    assert!(!h.menu.open);
    assert!(outlined(&h.draw(vec![]), trigger));
    h.draw(press(Key::Enter));
    assert!(h.menu.open);
    h.click(pos2(450., 310.));
    assert!(!h.menu.open);
}

#[test]
fn voice_submenu_selects_by_stable_id_and_escape_only_closes_one_level() {
    let mut h = Harness::new(Language::English);
    let out = h.open();
    let row = find(&out.widgets, "Voice").rect;
    let voices = app_voice::voices(Language::English);
    h.menu.picker = picker::Picker::fixture(Ok(voices.iter().collect()));
    h.draw(vec![]);
    let out = h.draw(vec![]);
    let target = find(&out.widgets, "Kai").rect;
    assert!(target.left() > row.right());
    h.draw(pointer(row.right_center() + vec2(5., 0.), None));
    h.click(target.center());
    assert!(!outlined(&h.draw(vec![]), row));
    assert!(matches!(h.action.take(), Some(Clicked::SetVoice("en-4"))));
    assert!(h.menu.open && !h.menu.picker.is_open());
    h.menu.picker = picker::Picker::fixture(Ok(vec![&voices[1]]));
    h.draw(vec![]);
    h.draw(press(Key::Escape));
    assert!(h.menu.open && !h.menu.picker.is_open());
    h.draw(press(Key::Escape));
    assert!(!h.menu.open);
}

#[test]
fn voice_picker_reports_empty_or_failed_lookup_and_accepts_the_only_choice() {
    let mut h = Harness::new(Language::Spanish);
    h.open();
    h.menu.picker = picker::Picker::fixture(Ok(vec![]));
    h.draw(vec![]);
    find(&h.draw(vec![]).widgets, "Sin voces instaladas");
    h.menu.picker = picker::Picker::fixture(Err(app_voice::InstallError::WorkerStopped));
    find(&h.draw(vec![]).widgets, Language::Spanish.text(Text::TryAgain));
    h.menu.picker = picker::Picker::fixture(Ok(vec![app_voice::find("es-1").unwrap()]));
    h.draw(vec![]);
    h.draw(press(Key::Enter));
    assert!(matches!(h.action.take(), Some(Clicked::SetVoice("es-1"))));
}

#[test]
fn about_ok_changes_fill_on_hover_without_a_border() {
    for theme in [Theme::Dark, Theme::Light] {
        let mut h = Harness::new(Language::English);
        h.window.set_theme(theme);
        let out = h.open();
        h.click(find(&out.widgets, &about::title(h.language)).rect.center());
        // Let the embedded dialog finish fading in before comparing colors.
        for _ in 0..15 {
            h.draw(vec![]);
        }
        let out = h.draw(vec![]);
        let ok = find(&out.widgets, "OK").rect;
        let fill = |out: &Output| {
            out.shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Rect(r) if r.rect.center().distance(ok.center()) < 1. => {
                        assert!(r.stroke.is_empty());
                        Some(r.fill)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let idle = fill(&out);
        assert_eq!(idle, Accent::of(h.window.context()));
        assert_ne!(idle, fill(&h.draw(pointer(ok.center(), None))));
        assert_eq!(idle, fill(&h.draw(pointer(ok.center(), Some(true)))));
    }
}

#[test]
fn about_survives_the_dropdown_and_reopens_after_close() {
    for language in Language::ALL {
        let mut h = Harness::new(language);
        for theme in [Theme::Dark, Theme::Light] {
            h.window.set_theme(theme);
            let out = h.open();
            let trigger = find(&out.widgets, language.text(Text::QuickMenu)).rect;
            let about = find(&out.widgets, &about::title(language)).rect;
            assert!(about.top() > find(&out.widgets, language.text(Text::CheckForUpdates)).rect.bottom());
            h.click(about.center());
            assert!(h.menu.about.is_some() && !h.menu.open);
            let out = h.draw(vec![]);
            let details = find(&out.widgets, language.text(Text::TechnicalDetails)).rect;
            for key in [Text::TechnicalDetails, Text::CopyDetails, Text::AboutOk] {
                let pos = find(&out.widgets, language.text(key)).rect.center();
                assert_eq!(h.draw(pointer(pos, None)).cursor, egui::CursorIcon::PointingHand);
            }
            h.click(details.center());
            let out = h.draw(vec![]);
            for text in [
                Text::AboutArchitecture,
                Text::AboutSystem,
                Text::CopyDetails,
                Text::AboutOk,
            ] {
                assert!(
                    h.window
                        .screen()
                        .contains_rect(find(&out.widgets, language.text(text)).rect)
                );
            }
            h.click(find(&out.widgets, language.text(Text::CopyDetails)).rect.center());
            let out = h.draw(vec![]);
            find(&out.widgets, language.text(Text::DetailsCopied));
            let ok = find(&out.widgets, language.text(Text::AboutOk)).rect;
            let close = find(&out.widgets, language.text(Text::Close)).rect;
            assert!(close.bottom() < details.top());
            assert!((close.right() - ok.right()).abs() < 16.);
            assert!(find(&out.widgets, language.text(Text::DetailsCopied)).rect.right() < ok.left());
            h.click(if theme == Theme::Dark {
                close.center()
            } else {
                ok.center()
            });
            assert!(h.menu.about.is_none());
            assert!(!outlined(&h.draw(vec![]), trigger));
        }
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn dragging_the_menu_button_does_not_move_the_window_or_open_the_menu() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut tools = super::super::Tools::default();
    let start = pos2(92., 16.);
    let end = pos2(170., 120.);
    for (position, pressed) in [(start, None), (start, Some(true)), (end, None), (end, Some(false))] {
        let out = window.run(pointer(position, pressed), |ui| {
            app_window::frame::main_bar(ui, Language::English, |ui| {
                tools.show(ui, Language::English);
            });
        });
        assert!(!out.commands.contains(&egui::ViewportCommand::StartDrag));
        assert!(!tools.menu.is_open());
    }
}

#[test]
fn keyboard_switches_accent_and_trigger_toggles_the_menu() {
    let mut h = Harness::new(Language::English);
    h.draw(vec![]);
    h.draw(press(Key::Tab));
    h.draw(press(Key::Enter));
    h.draw(vec![]);
    assert!(h.menu.is_open());
    h.draw(press(Key::Enter));
    assert!(matches!(h.action.take(), Some(Clicked::SetTheme(_))));
    for _ in 0..4 {
        h.draw(press(Key::ArrowRight));
    }
    h.draw(press(Key::Enter));
    assert!(matches!(h.action, Some(Clicked::SetAccent(AccentChoice::Fuchsia))));
    assert!(!h.menu.is_open());
    h.draw(press(Key::Enter));
    assert!(h.menu.is_open());
    h.click(pos2(92., 16.));
    assert!(!h.menu.is_open());
}

#[test]
fn language_hover_replaces_voices_and_selection_keeps_the_menu_open() {
    let mut h = Harness::new(Language::Spanish);
    let out = h.open();
    let row = find(&out.widgets, "Idioma").rect;
    h.menu.picker = picker::Picker::fixture(Ok(vec![app_voice::find("es-1").unwrap()]));
    h.draw(pointer(row.center(), None));
    for _ in 0..15 {
        h.draw(vec![]);
    }
    let out = h.draw(vec![]);
    for language in Language::ALL {
        let option = find(&out.widgets, language.text(Text::LanguageName)).rect;
        assert!(option.left() > row.right() && h.window.screen().contains_rect(option));
    }
    h.draw(pointer(row.right_center() + vec2(6., 0.), None));
    h.click(find(&out.widgets, "English").rect.center());
    assert!(matches!(h.action.take(), Some(Clicked::SetLanguage(Language::English))));
    assert!(h.menu.open && !h.menu.picker.is_open());
    h.language = Language::English;
    find(&h.draw(vec![]).widgets, "Language");
}

#[test]
fn language_click_keyboard_and_escape_work_one_level_at_a_time() {
    let mut h = Harness::new(Language::English);
    let out = h.open();
    h.click(find(&out.widgets, "Language").rect.center());
    h.draw(vec![]);
    assert!(h.menu.picker.is_open());
    h.draw(press(Key::Escape));
    assert!(h.menu.open && !h.menu.picker.is_open());
    h.draw(press(Key::ArrowRight));
    h.draw(vec![]);
    h.draw(press(Key::ArrowDown));
    h.draw(press(Key::Enter));
    assert!(matches!(h.action.take(), Some(Clicked::SetLanguage(Language::Spanish))));
    assert!(h.menu.open && !h.menu.picker.is_open());
}

#[test]
fn reset_panel_sizes_requires_a_custom_dimension_and_restores_only_keyboard_focus() {
    for language in Language::ALL {
        let label = language.text(Text::ResetPanelSizes);
        let mut h = Harness::new(language);
        let out = h.open();
        assert!(!out.widgets.iter().any(|w| w.text == language.text(Text::CloseProject)));
        let trigger = find(&out.widgets, language.text(Text::QuickMenu)).rect;
        let reset = find(&out.widgets, label).rect;
        h.click(reset.center());
        assert!(h.action.is_none() && h.menu.open);
        h.panel_sizes.agents_width = Some(380);
        h.draw(vec![]);
        h.click(reset.center());
        assert!(matches!(h.action.take(), Some(Clicked::ResetPanelSizes)));
        assert!(!h.menu.open);
        assert!(!outlined(&h.draw(vec![]), trigger));

        h.panel_sizes = Default::default();
        h.open();
        h.click(reset.center());
        assert!(h.action.is_none() && h.menu.open);
        h.panel_sizes.explorer_width = Some(350);
        h.draw(vec![]);
        h.click(reset.center());
        assert!(matches!(h.action.take(), Some(Clicked::ResetPanelSizes)));

        let mut h = Harness::new(language);
        h.panel_sizes.bottom_height = Some(300);
        h.updates = false;
        h.draw(vec![]);
        h.draw(press(Key::Tab));
        h.draw(press(Key::Enter));
        h.draw(vec![]);
        h.draw(press(Key::ArrowUp));
        h.draw(press(Key::ArrowUp));
        h.draw(press(Key::Enter));
        assert!(matches!(h.action.take(), Some(Clicked::ResetPanelSizes)));
        assert!(!h.menu.open);
        assert!(outlined(&h.draw(vec![]), trigger));
    }
}
