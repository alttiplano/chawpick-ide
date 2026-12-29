mod menu;
mod radar;

use super::Tool;
use app_design::theme::{self, Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{
    CursorIcon, FocusDirection, PointerButton, Pos2, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2,
};

use crate::ide::title_bar::icon_row::{IconRow, SIDE};

const LEFT_ICONS: [&str; 3] = [
    title_icon!("i-title-bar-left/upload.svg"),
    title_icon!("i-title-bar-left/settings.svg"),
    title_icon!("i-title-bar-left/menu.svg"),
];
const TOOL_GAP: f32 = 18.0;

fn tool_button(ui: &Ui, center: Pos2, id: &'static str) -> Response {
    let rect = Rect::from_center_size(center, vec2(30., 26.));
    ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn highlight(ui: &Ui, response: &Response) {
    paint_highlight(
        ui,
        response,
        crate::ide::title_bar::surface::menu_focus_visible(response),
    );
}

fn paint_highlight(ui: &Ui, response: &Response, show_focus: bool) {
    if response.hovered() || show_focus {
        ui.painter()
            .rect_filled(response.rect, 5., Accent::of(ui.ctx()).gamma_multiply(0.12));
    }
    if show_focus {
        ui.painter()
            .rect_stroke(response.rect, 5., (1., Accent::of(ui.ctx())), StrokeKind::Inside);
    }
}

#[derive(Default)]
pub(in crate::ide::title_bar) struct Tools {
    icons: IconRow,
    pub(in crate::ide::title_bar) radar: radar::Radar,
    settings_opened_by_pointer: bool,
    pub(in crate::ide::title_bar) menu: menu::Menu,
}

impl Tools {
    pub(super) fn show(&mut self, ui: &Ui, language: Language) -> (Pos2, Option<Tool>) {
        let first = ui.available_rect_before_wrap().left_center() + vec2(theme::FRAME_MARGIN, 0.);
        let step = vec2(SIDE + TOOL_GAP, 0.);
        let radar = self.radar.button(ui, first, language);
        let gear = tool_button(ui, first + step, "settings");
        gear.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), language.text(Text::Settings)));
        if gear.clicked() {
            self.settings_opened_by_pointer = gear.clicked_by(PointerButton::Primary);
            if self.settings_opened_by_pointer {
                // Only keyboard activation should transfer the gear's focus to the close button.
                gear.surrender_focus();
            }
        }
        // Restoring focus keeps Enter working without leaving a ring after a pointer click.
        let show_focus =
            gear.has_focus() && (!self.settings_opened_by_pointer || gear.focused_via() != Some(FocusDirection::None));
        paint_highlight(ui, &gear, show_focus);
        let center = first + 2. * step;
        let trigger = self.menu.button(ui, center, language);
        if gear.clicked() || trigger.clicked() {
            self.radar.dismiss();
        }
        let highlight = if self.radar.is_open() || radar.hovered() {
            Some(0)
        } else if gear.hovered() || show_focus {
            Some(1)
        } else {
            (self.menu.is_open() || trigger.hovered()).then_some(2)
        };
        let palette = Palette::of(ui.ctx());
        let mut colors = [palette.muted.lerp_to_gamma(palette.foreground, 0.48); 3];
        if let Some(i) = highlight {
            colors[i] = palette.foreground;
        }
        let end = self.icons.paint(ui, LEFT_ICONS, [0, 1, 2], colors, first, TOOL_GAP);
        let clicked = if radar.clicked() {
            Some(Tool::Radar)
        } else if gear.clicked() {
            Some(Tool::Settings(gear.id))
        } else {
            trigger.clicked().then_some(Tool::Menu)
        };
        (end, clicked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::svg;
    use eframe::egui;

    #[test]
    fn left_icons_preserve_the_arrow_baseline_gear_cutout_and_menu_bars() {
        for scale in [1., 1.5, 2.] {
            let [upload, settings, menu] = LEFT_ICONS.map(|source| svg::render(source, scale).unwrap());
            let column = |image: &egui::ColorImage, y: f32| image[(image.width() / 2, (y * scale) as usize)].a();
            assert!(column(&upload, 5.) > 200 && column(&upload, 11.) < 20 && column(&upload, 14.) > 200);
            assert!(column(&settings, 3.) > 200 && column(&settings, 8.) < 20);
            let bars = (0..menu.height())
                .map(|y| menu[(menu.width() / 2, y)].a() > 40)
                .collect::<Vec<_>>();
            assert_eq!(bars.windows(2).filter(|pair| pair == &[false, true]).count(), 3);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn tools_stay_on_the_left_when_resizing_the_title_bar() {
        let mut window = crate::test_support::Window::new(crate::INITIAL_SIZE, 1., 1.);
        let mut tools = Tools::default();
        for (size, scale) in [
            (crate::INITIAL_SIZE, 1.),
            (crate::MIN_SIZE, 1.5),
            (crate::INITIAL_SIZE, 2.),
        ] {
            window.resize(size * scale, scale, 1.);
            for theme in [egui::Theme::Light, egui::Theme::Dark] {
                window.set_theme(theme);
                let out = window.run(vec![], |ui| {
                    app_window::frame::main_bar(ui, app_i18n::Language::English, |ui| {
                        tools.show(ui, Language::English);
                    });
                });
                let mut previous = None;
                for id in tools.icons.texture_ids() {
                    let rect = out
                        .shapes
                        .iter()
                        .find_map(|item| match &item.shape {
                            egui::Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.calc_bounds()),
                            _ => None,
                        })
                        .unwrap();
                    if let Some(right) = previous {
                        assert_eq!(rect.left() - right, TOOL_GAP);
                    }
                    assert!(rect.left() > 0. && rect.right() < size.x / 2.);
                    assert_eq!(rect.center().y, app_window::frame::BAR_HEIGHT / 2.);
                    previous = Some(rect.right());
                }
            }
        }
    }

    #[test]
    fn empty_workspace_keeps_the_arrow_outside_open_tools() {
        use crate::ide::{Ide, radar::RadarView, title_bar::MenuSelection};
        use crate::test_support::{Window, find};
        use app_window::test_support::pointer;

        let lang = Language::English;
        for tool in [Text::Radar, Text::QuickMenu] {
            let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
            let mut ide = Ide::default();
            let mut draw = |events| {
                window.run(events, |ui| {
                    let tools = &mut ide.title_bar.left.tools;
                    egui::Panel::top("tools").exact_size(32.).show(ui, |ui| {
                        tools.show(ui, lang);
                    });
                    tools.radar.overlay(
                        ui,
                        lang,
                        RadarView {
                            preferences: &Default::default(),
                            history: &Default::default(),
                            failed: false,
                        },
                        false,
                    );
                    tools.menu.overlay(
                        ui,
                        lang,
                        true,
                        false,
                        MenuSelection {
                            project_open: false,
                            voice: None,
                            explorer_side: Default::default(),
                        },
                        app_design::motion::MotionPreference::Reduced,
                    );
                    ide.show_workspace(ui, lang, &app_project::Session::default());
                })
            };
            let trigger = find(&draw(vec![]).widgets, lang.text(tool)).rect.center();
            draw(pointer(trigger, Some(true)));
            draw(pointer(trigger, Some(false)));
            let out = draw(vec![]);
            assert_eq!(out.cursor, CursorIcon::PointingHand);
            for x in [100., 400.] {
                let point = egui::pos2(x, crate::INITIAL_SIZE.y - 50.);
                assert_eq!(
                    draw(pointer(point, None)).cursor,
                    CursorIcon::Default,
                    "{tool:?} at {point:?}"
                );
            }
            if tool == Text::QuickMenu {
                let label = find(&out.widgets, lang.text(Text::MenuAgents)).rect.center();
                assert_eq!(draw(pointer(label, None)).cursor, CursorIcon::Default);
                let button = find(&out.widgets, lang.text(Text::AgentsLeft)).rect.center();
                assert_eq!(draw(pointer(button, None)).cursor, CursorIcon::PointingHand);
            }
            assert!(ide.title_bar.tools_open());
        }
    }

    #[test]
    fn launcher_shortcut_replaces_each_left_tool_and_focuses_notes() {
        use crate::ide::{Ide, status_bar::MenuShortcut};
        use crate::test_support::{Window, find, press};
        use app_window::test_support::{PRIMARY_MODIFIER, pointer};
        use egui::{Event, Key, Modifiers};

        let lang = Language::English;
        let motion = app_design::motion::MotionPreference::Reduced;
        for tool in [Text::Radar, Text::Settings, Text::QuickMenu] {
            let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
            let folder = tempfile::tempdir().unwrap();
            let mut store = app_preferences::PreferenceStore::load_from(folder.path().join("settings.json"));
            let mut ide = Ide::default();
            let mut draw = |events| {
                let out = window.run(events, |ui| {
                    let mut menu = MenuShortcut::default();
                    ide.handle_shortcuts(ui.ctx(), &store.preferences().controls, &mut menu);
                    let action = egui::Panel::top("bar")
                        .exact_size(theme::WINDOW_BAR_HEIGHT)
                        .show(ui, |ui| ide.title_bar.left.tools.show(ui, lang).1)
                        .inner;
                    let opener = if let Some(Tool::Settings(id)) = action {
                        Some(id)
                    } else {
                        None
                    };
                    ide.status_bar.show(ui, None, lang, None, menu);
                    ide.show_mini_apps(ui, lang, None, motion);
                    ide.show_settings(
                        ui.ctx(),
                        opener,
                        app_settings::View {
                            language: lang,
                            store: &mut store,
                            profile: None,
                            motion,
                            updates: false,
                        },
                    );
                });
                (
                    out,
                    ide.title_bar.tools_open() || ide.settings.is_some(),
                    ide.status_bar.start_menu_open(),
                    ide.mini_app.is_some(),
                )
            };
            let pos = find(&draw(vec![]).0.widgets, lang.text(tool)).rect.center();
            draw(pointer(pos, Some(true)));
            draw(pointer(pos, Some(false)));
            assert!(draw(vec![]).1);
            let toggle = |pressed| Event::Key {
                key: Key::Pipe,
                physical_key: Some(Key::Backtick),
                pressed,
                repeat: false,
                modifiers: PRIMARY_MODIFIER | Modifiers::ALT,
            };
            let (_, old, open, _) = draw(vec![toggle(true)]);
            assert!(!old && open, "{}", lang.text(tool));
            draw(vec![toggle(false)]);
            draw(vec![]);
            assert!(draw(press(Key::Enter)).3, "{}", lang.text(tool));
        }
    }

    #[test]
    fn gear_opens_settings_and_keyboard_focus_returns_after_dismissal() {
        use crate::ide::Ide;
        use crate::test_support::{Window, find, press};
        use app_window::test_support::pointer;
        use egui::{Event, Key};

        let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let folder = tempfile::tempdir().unwrap();
        let mut store = app_preferences::PreferenceStore::load_from(folder.path().join("settings.json"));
        let mut ide = Ide::default();
        let mut tools = Tools::default();
        let mut draw = |events: Vec<Event>| {
            window.run(events, |ui| {
                let action = egui::Panel::top("bar")
                    .exact_size(theme::WINDOW_BAR_HEIGHT)
                    .show(ui, |ui| tools.show(ui, Language::English).1)
                    .inner;
                let opener = match action {
                    Some(Tool::Settings(id)) => Some(id),
                    Some(Tool::Menu | Tool::Radar) => panic!("unexpected tool"),
                    None => None,
                };
                ide.show_settings(
                    ui.ctx(),
                    opener,
                    app_settings::View {
                        language: Language::English,
                        store: &mut store,
                        profile: None,
                        motion: app_design::motion::MotionPreference::Reduced,
                        updates: false,
                    },
                );
            })
        };
        let gear = find(&draw(vec![]).widgets, "Settings").rect;
        let outlined = |output: &crate::test_support::Output, button: Rect| {
            output.shapes.iter().any(|item| {
                matches!(&item.shape, egui::Shape::Rect(r) if button.contains_rect(r.rect) && !r.stroke.is_empty())
            })
        };
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            draw(pointer(gear.center(), Some(true)));
            draw(pointer(gear.center(), Some(false)));
            let opened = draw(vec![]);
            let close = find(&opened.widgets, "Close").rect;
            assert!(!outlined(&opened, close));
            draw(pointer(close.center(), Some(true)));
            draw(pointer(close.center(), Some(false)));
            assert!(!draw(vec![]).widgets.iter().any(|item| item.text == "Close"));
            assert!(!outlined(&draw(vec![]), gear));
        }
        draw(press(Key::Enter));
        let opened = draw(vec![]);
        assert!(outlined(&opened, find(&opened.widgets, "Close").rect));
        draw(press(Key::Escape));
        assert!(!draw(vec![]).widgets.iter().any(|item| item.text == "Close"));
        assert!(outlined(&draw(vec![]), gear));
        draw(press(Key::Enter));
        find(&draw(vec![]).widgets, "Close");
    }
}
