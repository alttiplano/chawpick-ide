use app_design::{
    components::BarButton,
    theme::{self, Palette},
};
use app_i18n::{Language, Text};
use egui::{Align2, Color32, Context, CornerRadius, Frame, Id, Modal, Rect, Shadow, StrokeKind, Theme, Ui, Vec2, vec2};

const TARGET: Vec2 = vec2(1120., 720.);
const RADIUS: u8 = 14;
// Keep the title bar and status bar visible around the dialog.
const MARGIN: Vec2 = vec2(theme::FRAME_MARGIN, theme::WINDOW_BAR_HEIGHT + 8.);

pub struct Settings {
    opener: Id,
    closing: bool,
}

impl Settings {
    pub fn open(opener: Id) -> Self {
        Self { opener, closing: false }
    }

    /// Draw while open. Returns true when the owner should dismiss the dialog.
    pub fn show(&mut self, ctx: &Context, language: Language) -> bool {
        // egui blocks the opener until the pass after the modal was last drawn.
        if self.closing {
            ctx.memory_mut(|memory| memory.request_focus(self.opener));
            ctx.request_repaint();
            return true;
        }
        let id = self.opener.with("settings_modal");
        let dark = ctx.theme() == Theme::Dark;
        let viewport = ctx.content_rect().size();
        let size = (viewport - MARGIN * 2.).max(Vec2::ZERO).min(TARGET);
        // Center with this pass's dimensions, even while egui still remembers the previous size.
        let area = Modal::default_area(id)
            .anchor(Align2::LEFT_TOP, (viewport - size) * 0.5)
            .constrain(false)
            .default_size(size)
            .fade_in(false)
            .accessible_name(language.text(Text::Settings));
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(Color32::from_black_alpha(if dark { 155 } else { 90 }))
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                let bounds = ui.min_rect();
                paint_panels(ui, bounds, dark);
                self.close_button(ui, bounds, language)
            });
        self.closing = modal.inner || modal.should_close();
        if self.closing {
            ctx.request_repaint();
        }
        false
    }

    fn close_button(&self, ui: &mut Ui, bounds: Rect, language: Language) -> bool {
        let id = ui.scope_id().with("close");
        let center = bounds.right_top() + vec2(-28., 28.);
        let rect = Rect::from_center_size(center, Vec2::splat(theme::BUTTON_HEIGHT));
        let (close, color) = BarButton::Standard.show(ui, rect, id, language.text(Text::Close), Palette::of(ui.ctx()));
        if ui.memory(|memory| memory.has_focus(self.opener)) {
            close.request_focus();
        }
        if let Some(color) = color {
            for offset in [vec2(6., 6.), vec2(6., -6.)] {
                ui.painter()
                    .line_segment([center - offset, center + offset], (1.5, color));
            }
        }
        close.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

fn paint_panels(ui: &Ui, bounds: Rect, dark: bool) {
    let palette = Palette::of(ui.ctx());
    let painter = ui.painter();
    let shadow = Shadow {
        offset: [0, 12],
        blur: 40,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 140 } else { 48 }),
    };
    painter.add(shadow.as_shape(bounds, RADIUS));
    painter.rect_filled(bounds, RADIUS, palette.background);
    let width = (bounds.width() * 0.26).clamp(176., 290.).min(bounds.width() * 0.4);
    let sidebar = bounds.with_max_x(bounds.left() + width);
    let radius = CornerRadius {
        nw: RADIUS,
        sw: RADIUS,
        ..CornerRadius::ZERO
    };
    let fill = palette.background.lerp_to_gamma(palette.foreground, 0.035);
    painter.rect_filled(sidebar, radius, fill);
    painter.vline(
        sidebar.right(),
        bounds.y_range(),
        (1., palette.muted.gamma_multiply(0.22)),
    );
    painter.rect_stroke(
        bounds,
        RADIUS,
        (1., palette.muted.gamma_multiply(0.38)),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests;
