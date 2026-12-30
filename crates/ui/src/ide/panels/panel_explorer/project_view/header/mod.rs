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
        let width = ui.available_width();
        let height = ui.text_style_height(&egui::TextStyle::Heading).max(27.);
        let palette = Palette::of(ui.ctx());
        let controls = if has_root {
            ui.spacing_mut().item_spacing.x = 2.;
            28. + 2. * 24. + 3. * ui.spacing().item_spacing.x
        } else {
            28. + ui.spacing().item_spacing.x
        };
        let size = vec2((width - controls).max(1.), height);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(size);
            let title = egui::RichText::new(language.text(Text::Explorer))
                .text_style(egui::TextStyle::Body)
                .color(palette.muted);
            ui.add(egui::Label::new(title).truncate());
        });
        if has_root {
            action = create_buttons(ui, language, enabled, height, icons);
        }
        let trigger = ui.add_enabled(enabled, egui::Button::new("").frame(false).min_size(vec2(28., height)));
        let label = language.text(Text::ExplorerActions);
        trigger.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let trigger = trigger.on_hover_text(label);
        let popup = Popup::default_response_id(&trigger);
        let active = trigger.has_focus() || trigger.hovered() || Popup::is_id_open(ui.ctx(), popup);
        let color = if active {
            Accent::of(ui.ctx())
        } else if enabled {
            palette.foreground
        } else {
            palette.muted
        };
        for x in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(trigger.rect.center() + vec2(x, 0.), 1.3, color);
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
    divider(ui);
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
        } else if enabled {
            palette.foreground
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

fn divider(ui: &mut Ui) {
    let egui::widget_style::SeparatorStyle { spacing, stroke } =
        ui.widget_style(ui.next_auto_id(), &Default::default());
    // Register the response that widget_style looks up on the next frame.
    let (rect, _) = ui.allocate_at_least(vec2(ui.available_width(), spacing), egui::Sense::hover());
    let mut y = rect.center().y;
    stroke.round_center_to_pixel(ui.pixels_per_point(), &mut y);
    let fade = (rect.width() * 0.25).clamp(1., 64.);
    let path = vec![
        egui::pos2(rect.left(), y),
        egui::pos2(rect.left() + fade, y),
        egui::pos2(rect.right() - fade, y),
        egui::pos2(rect.right(), y),
    ];
    let line = egui::epaint::PathStroke::new_uv(stroke.width, move |_, pos| {
        let edge = (pos.x - rect.left()).min(rect.right() - pos.x);
        stroke.color.gamma_multiply(0.65 * (edge / fade).clamp(0., 1.))
    });
    ui.painter().add(egui::Shape::line(path, line));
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
                bar.show(ui, Language::English);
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
                if lines == 1 {
                    assert_eq!(points.len(), 3);
                    assert_eq!(sample(1), accent.color(theme));
                    assert!(points[0].x < points[1].x && points[2].x < points[1].x);
                    assert_eq!(points[0].y, points[1].y);
                    assert!(points[2].y > points[1].y);
                } else {
                    assert_ne!(sample(1), accent.color(theme));
                }
                lines += 1;
            }
            assert_eq!(lines, 3);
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
                    bar.show(ui, language);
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
            for _ in 0..4 {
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
