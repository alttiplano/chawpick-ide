use app_design::motion::MotionPreference;
use app_design::theme::{self, Palette};
use app_i18n::{Language, Text};
use app_preferences::{Mode, Shortcut};
use eframe::egui::{self, CursorIcon, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, vec2};

use crate::ide::title_bar::surface;

const HEIGHT: f32 = 26.;
const SLANT: f32 = 10.;

pub(super) fn show(
    current: &mut Mode,
    ui: &Ui,
    tools_end: Pos2,
    language: Language,
    motion: MotionPreference,
    shortcuts: [Option<Shortcut>; 2],
) {
    let start = tools_end.x + 16.;
    let free = ui.available_rect_before_wrap();
    // Leave space for the centered wordmark and any active update button.
    let limit = (free.right() - theme::BUTTON_GAP)
        .min(ui.ctx().content_rect().center().x - surface::brand_half_width(ui) - theme::BUTTON_GAP);
    let width = ((limit - start - SLANT - surface::CONTROL_GAP) / 2.).floor().min(74.);
    if width < 48. {
        return;
    }
    let options = [(Mode::Code, Text::CodeMode), (Mode::Zen, Text::ZenMode)];
    let buttons = options.map(|(mode, key)| {
        let x = start
            + SLANT / 2.
            + if mode == Mode::Code {
                0.
            } else {
                width + surface::CONTROL_GAP
            };
        let rect = Rect::from_min_size(egui::pos2(x, tools_end.y - HEIGHT / 2.), vec2(width, HEIGHT));
        let response = ui
            .interact(rect, ui.scope_id().with(mode), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            *current = mode;
        }
        (mode, language.text(key), response)
    });
    if buttons.iter().any(|(_, _, button)| button.has_focus()) {
        let target = ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                Some(&buttons[0])
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                Some(&buttons[1])
            } else {
                None
            }
        });
        if let Some((mode, _, button)) = target {
            ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            button.request_focus();
            *current = *mode;
        }
    }
    for (mode, label, response) in buttons {
        let selected = *current == mode;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, label));
        paint(ui, &response, label, mode, selected, motion);
        if let Some(key) = shortcuts[mode as usize] {
            response.on_hover_ui(|ui| {
                let action = match mode {
                    Mode::Code => Text::SwitchCode,
                    Mode::Zen => Text::SwitchZen,
                };
                super::super::shortcut_tooltip(ui, language, language.text(action), Some(key));
            });
        }
    }
}

fn paint(ui: &Ui, response: &Response, label: &str, mode: Mode, selected: bool, motion: MotionPreference) {
    let palette = Palette::of(ui.ctx());
    let rect = response.rect;
    let skew = vec2(SLANT / 2., 0.);
    let points = [
        rect.left_top() + skew,
        rect.right_top() + skew,
        rect.right_bottom() - skew,
        rect.left_bottom() - skew,
    ];
    let painter = ui.painter();
    surface::mode(ui, points, response, mode, selected, motion);

    let color = if selected || response.hovered() {
        palette.foreground
    } else {
        palette.muted
    };
    let font = theme::fonts::preview(app_preferences::FontChoice {
        family: app_preferences::Typeface::Geist,
        weight: if selected {
            app_preferences::FontWeight::SemiBold
        } else {
            app_preferences::FontWeight::Regular
        },
        size: 13,
    });
    let font = if ui.fonts(|f| f.definitions().families.contains_key(&font.family)) {
        font
    } else {
        egui::FontId::proportional(13.)
    };
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, color);
}

#[cfg(test)]
mod tests;
