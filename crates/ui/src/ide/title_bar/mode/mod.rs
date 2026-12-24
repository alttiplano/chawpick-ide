use app_design::theme::{self, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, vec2};

use super::surface;

const HEIGHT: f32 = 26.;
const SLANT: f32 = 13.;
const GAP: f32 = 3.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(in crate::ide) enum Mode {
    #[default]
    Code,
    Zen,
}

impl Mode {
    pub(in crate::ide) fn show(&mut self, ui: &Ui, tools_end: Pos2, language: Language) {
        let start = tools_end.x + 16.;
        let free = ui.available_rect_before_wrap();
        // Leave space for the centered wordmark and any active update button.
        let limit = (free.right() - theme::BUTTON_GAP)
            .min(ui.ctx().content_rect().center().x - surface::brand_half_width(ui) - theme::BUTTON_GAP);
        let width = ((limit - start - SLANT - GAP) / 2.).floor().min(74.);
        if width < 48. {
            return;
        }
        let options = [(Self::Code, Text::CodeMode), (Self::Zen, Text::ZenMode)];
        let buttons = options.map(|(mode, key)| {
            let x = start + SLANT / 2. + if mode == Self::Code { 0. } else { width + GAP };
            let rect = Rect::from_min_size(egui::pos2(x, tools_end.y - HEIGHT / 2.), vec2(width, HEIGHT));
            let response = ui
                .interact(rect, ui.scope_id().with(mode), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                *self = mode;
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
                *self = *mode;
            }
        }
        for (mode, label, response) in buttons {
            let selected = *self == mode;
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, label));
            paint(ui, &response, label, selected);
        }
    }
}

fn paint(ui: &Ui, response: &Response, label: &str, selected: bool) {
    let palette = Palette::of(ui.ctx());
    let hovered = response.hovered();
    let blend = |weight| palette.background.lerp_to_gamma(palette.foreground, weight);
    let (top, bottom) = match (selected, hovered) {
        (true, _) => (blend(0.19), blend(0.11)),
        (false, true) => (blend(0.12), blend(0.06)),
        (false, false) => surface::idle_gradient(palette),
    };

    let rect = response.rect;
    let skew = vec2(SLANT / 2., 0.);
    let points = [
        rect.left_top() + skew,
        rect.right_top() + skew,
        rect.right_bottom() - skew,
        rect.left_bottom() - skew,
    ];
    let painter = ui.painter();
    let border = if response.has_focus() {
        palette.foreground
    } else if selected {
        blend(0.32)
    } else {
        surface::idle_border(palette)
    };
    surface::bevel(ui, points, top, bottom, border);

    let color = if selected && ui.ctx().theme() == egui::Theme::Dark {
        Color32::WHITE
    } else if selected || hovered {
        palette.foreground
    } else {
        palette.muted.lerp_to_gamma(palette.foreground, 0.25)
    };
    let text = egui::RichText::new(label)
        .size(13.)
        .extra_letter_spacing(1.)
        .strong()
        .color(color);
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        rect.width(),
        egui::TextStyle::Button,
    );
    painter.galley(rect.center() - galley.size() / 2., galley, color);
}

#[cfg(test)]
mod tests;
