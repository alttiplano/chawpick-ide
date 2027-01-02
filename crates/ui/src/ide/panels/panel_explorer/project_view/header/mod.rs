use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_project::EditKind;
use eframe::egui::{self, Popup, Ui, emath::GuiRounding as _, vec2};

use crate::ide::svg::paint_icon;

const FILE_ICON: &str = app_assets::icon!("layout/panels/explorer/new-file.svg");
const FOLDER_ICON: &str = app_assets::icon!("layout/panels/explorer/new-folder.svg");

#[derive(Default)]
pub(super) struct Icons {
    file: Option<egui::TextureHandle>,
    folder: Option<egui::TextureHandle>,
}

pub(super) const NEW_FILE: &str = if cfg!(target_os = "macos") { "⌥X" } else { "Alt+X" };
pub(super) const NEW_FOLDER: &str = if cfg!(target_os = "macos") { "⌥C" } else { "Alt+C" };

pub(super) enum Action {
    Create(EditKind),
    Refresh,
    Collapse,
}

pub(super) fn show(
    ui: &mut Ui,
    language: Language,
    enabled: bool,
    has_root: bool,
    icons: &mut Icons,
) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        let palette = Palette::of(ui.ctx());
        let controls = if has_root {
            ui.spacing_mut().item_spacing.x = 2.;
            28. + 2. * 24. + 3. * ui.spacing().item_spacing.x
        } else {
            28. + ui.spacing().item_spacing.x
        };
        let height = super::super::title(ui, language.text(Text::Explorer), controls);
        if has_root {
            action = create_buttons(ui, language, enabled, height, icons);
        }
        let trigger = ui.add_enabled(enabled, egui::Button::new("").frame(false).min_size(vec2(28., height)));
        let label = language.text(Text::ExplorerActions);
        trigger.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let trigger = trigger
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label);
        if enabled && trigger.hovered() {
            let face = egui::Rect::from_center_size(trigger.rect.center(), vec2(23., 23.));
            ui.painter().rect_filled(face, 5., palette.control_hover);
        }
        let popup = Popup::default_response_id(&trigger);
        let color = if trigger.has_focus() {
            Accent::of(ui.ctx())
        } else if enabled && (trigger.hovered() || Popup::is_id_open(ui.ctx(), popup)) {
            palette.foreground
        } else {
            palette.muted
        };
        for x in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(trigger.rect.center() + vec2(x, 0.), 1.5, color);
        }
        if !enabled {
            Popup::close_id(ui.ctx(), popup);
            return;
        }
        let pointer = trigger.clicked_by(egui::PointerButton::Primary);
        let keyboard_open = trigger.clicked() && !pointer;
        let mut escape = false;
        let mut mouse_action = false;
        Popup::menu(&trigger).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            ui.set_min_width(132.);
            for (key, command) in [
                (Text::RefreshExplorer, Action::Refresh),
                (Text::CollapseAll, Action::Collapse),
            ] {
                let item = ui.button(language.text(key));
                if keyboard_open && key == Text::RefreshExplorer {
                    item.request_focus();
                }
                escape |= (item.has_focus() || item.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
                if item.clicked() {
                    mouse_action = item.clicked_by(egui::PointerButton::Primary);
                    action = Some(command);
                    ui.close();
                }
            }
        });
        if mouse_action || pointer {
            trigger.surrender_focus();
        } else if matches!(action, Some(Action::Refresh | Action::Collapse)) || escape {
            trigger.request_focus();
        }
    });
    super::super::divider(ui);
    action
}

fn create_buttons(ui: &mut Ui, language: Language, enabled: bool, height: f32, icons: &mut Icons) -> Option<Action> {
    let palette = Palette::of(ui.ctx());
    let mut action = None;
    for (kind, key, shortcut, source, texture) in [
        (EditKind::NewFile, Text::NewFile, NEW_FILE, FILE_ICON, &mut icons.file),
        (
            EditKind::NewFolder,
            Text::NewFolder,
            NEW_FOLDER,
            FOLDER_ICON,
            &mut icons.folder,
        ),
    ] {
        let title = language.text(key);
        let label = language.text_with(Text::PanelTooltip, &[("action", title), ("shortcut", shortcut)]);
        let button = ui.add_enabled(enabled, egui::Button::new("").frame(false).min_size(vec2(24., height)));
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
        let button = button
            .on_hover_text(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if button.hovered() || button.has_focus() {
            Accent::of(ui.ctx())
        } else {
            palette.muted
        };
        let rect =
            egui::Rect::from_center_size(button.rect.center(), vec2(16., 16.)).round_to_pixels(ui.pixels_per_point());
        paint_icon(ui, texture, source, 16., rect, color);
        if button.clicked() {
            if button.clicked_by(egui::PointerButton::Primary) {
                button.surrender_focus();
            }
            action = Some(Action::Create(kind));
        }
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    #[test]
    fn both_lines_fade_at_the_edges_and_only_the_tab_uses_the_accent() {
        for (theme, width, scale, accent) in [
            (egui::Theme::Light, 170., 1., Accent::Blue),
            (egui::Theme::Dark, 293., 1.5, Accent::Green),
            (egui::Theme::Dark, 480., 2., Accent::Orange),
        ] {
            let window = Window::new(vec2(width, 320.) * scale, scale, 1.);
            window.set_theme(theme);
            accent.apply(window.context());
            let mut icons = Icons::default();
            let mut bar = super::super::super::activity_bar::ActivityBar::default();
            let output = window.run_at(0., vec![], |ui| {
                bar.show(ui, Language::English, [None; 3], 0);
                show(ui, Language::English, true, true, &mut icons);
            });
            for texture in [icons.file, icons.folder] {
                assert_eq!(texture.unwrap().resolution(), [(16. * scale) as usize; 2]);
            }
            let mut lines = 0;
            for item in output.shapes {
                let egui::Shape::Path(path) = item.shape else { continue };
                let egui::epaint::ColorMode::UV(color) = path.stroke.color else {
                    continue;
                };
                let points = &path.points;
                let sample = |index: usize| color(item.clip_rect, points[index]);
                assert_eq!(sample(0), egui::Color32::TRANSPARENT);
                assert_eq!(sample(points.len() - 1), egui::Color32::TRANSPARENT);
                assert!(sample(1).a() > 0);
                assert_eq!(sample(1), sample(points.len() - 2));
                assert_ne!(sample(1), accent.color(theme));
                if lines == 0 {
                    let mid = points.len() / 2;
                    assert_eq!(sample(mid - 1), accent.color(theme));
                    assert_eq!(sample(mid), accent.color(theme));
                    assert!(points[mid].y < points[0].y);
                    let sides = &points[2..points.len() - 2];
                    assert!(sides.len() > 4);
                    for (left, right) in sides.iter().zip(sides.iter().rev()) {
                        assert_eq!(left.y, right.y);
                    }
                }
                lines += 1;
            }
            assert_eq!(lines, 2);
        }
    }

    #[test]
    fn header_icons_highlight_on_hover_and_while_the_menu_is_open() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let window = Window::new(vec2(240., 320.), 1., 1.);
            window.set_theme(theme);
            let mut icons = Icons::default();
            let mut draw = |events| {
                let output = window.run(events, |ui| {
                    show(ui, Language::English, true, true, &mut icons);
                });
                output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        egui::Shape::Mesh(mesh) => Some((mesh.calc_bounds().center(), mesh.vertices[0].color)),
                        egui::Shape::Circle(dot) => {
                            assert_eq!(dot.radius, 1.5);
                            Some((dot.center, dot.fill))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let palette = Palette::of(window.context());
            let idle = draw(vec![]);
            assert_eq!(idle.len(), 5);
            assert!(idle.iter().all(|(_, color)| *color == palette.muted));
            for index in [0, 1, 3] {
                let hovered = draw(pointer(idle[index].0, None));
                let mut expected = [palette.muted; 5];
                if index < 2 {
                    expected[index] = Accent::of(window.context());
                } else {
                    expected[2..].fill(palette.foreground);
                }
                assert!(hovered.iter().map(|entry| entry.1).eq(expected));
            }
            assert_eq!(draw(pointer(egui::pos2(10., 100.), None)), idle);
            draw(pointer(idle[3].0, Some(true)));
            draw(pointer(idle[3].0, Some(false)));
            let open = draw(pointer(egui::pos2(10., 100.), None));
            assert!(Popup::is_any_open(window.context()));
            assert!(open[2..5].iter().all(|(_, color)| *color == palette.foreground));
        }
    }

    #[test]
    fn actions_are_localized_and_pointer_dismissal_leaves_no_focus() {
        for language in Language::ALL {
            let window = Window::new(vec2(170., 320.), 1., 1.);
            let mut icons = Icons::default();
            let mut bar = super::super::super::activity_bar::ActivityBar::default();
            let mut draw = |events| {
                let mut action = None;
                let widgets = window.frame(events, |ui| {
                    bar.show(ui, language, [None; 3], 0);
                    action = show(ui, language, true, true, &mut icons).or(action.take());
                });
                (widgets, action)
            };
            let (initial, _) = draw(vec![]);
            find(&initial, language.text(Text::ExplorerFiles));
            find(&initial, language.text(Text::ExplorerSearch));
            let trigger = find(&initial, language.text(Text::ExplorerActions)).rect.center();
            draw(pointer(trigger, Some(true)));
            draw(pointer(trigger, Some(false)));
            let menu = draw(vec![]).0;
            find(&menu, language.text(Text::CollapseAll));
            let refresh = find(&menu, language.text(Text::RefreshExplorer)).rect.center();
            draw(pointer(refresh, Some(true)));
            assert!(matches!(draw(pointer(refresh, Some(false))).1, Some(Action::Refresh)));
            draw(vec![]);
            assert!(window.context().memory(|m| m.focused().is_none()));
            for _ in 0..6 {
                draw(press(egui::Key::Tab));
            }
            let trigger_id = window.context().memory(|m| m.focused()).unwrap();
            draw(press(egui::Key::Enter));
            find(&draw(vec![]).0, language.text(Text::CollapseAll));
            draw(press(egui::Key::Escape));
            assert!(!Popup::is_any_open(window.context()));
            assert!(window.context().memory(|m| m.has_focus(trigger_id)));
            draw(press(egui::Key::Enter));
            draw(vec![]);
            draw(press(egui::Key::ArrowDown));
            draw(vec![]);
            assert!(matches!(draw(press(egui::Key::Enter)).1, Some(Action::Collapse)));
        }
    }
}
