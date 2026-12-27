use super::MiniApp;
use app_design::{
    components::{BarButton, paint_close_icon},
    theme::{self, Palette},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, Color32, Context, Id, Modal, Rect, Ui, Vec2, vec2};

pub(in crate::ide) struct Dialog {
    app: MiniApp,
    opener: Id,
    restore_focus: bool,
    icons: super::icons::Icons,
}

impl Dialog {
    pub(in crate::ide) fn open(app: MiniApp, opener: Id) -> Self {
        Self {
            app,
            opener,
            restore_focus: false,
            icons: Default::default(),
        }
    }

    pub(in crate::ide) fn show(&mut self, ctx: &Context, language: Language, notes: &mut app_notes::Notes) -> bool {
        // egui only accepts focus outside the modal on the next pass.
        if self.restore_focus {
            ctx.memory_mut(|memory| memory.request_focus(self.opener));
            ctx.request_repaint();
            return true;
        }
        let viewport = ctx.content_rect().size();
        let margin = viewport * 0.05;
        let size = viewport - margin * 2.;
        let id = self.opener.with(self.app);
        let area = Modal::default_area(id)
            .anchor(Align2::LEFT_TOP, margin)
            .default_size(size)
            .constrain(false)
            .fade_in(false)
            .accessible_name(self.app.name(language));
        let palette = Palette::of(ctx);
        let frame = egui::Frame::NONE
            .corner_radius(14)
            .fill(palette.background)
            .stroke((1., palette.muted.gamma_multiply(0.38)))
            .shadow(ctx.style_of(ctx.theme()).visuals.window_shadow);
        let backdrop = if ctx.theme() == egui::Theme::Dark { 155 } else { 90 };
        let escape = !egui::Popup::is_any_open(ctx)
            && !notes.confirming_delete()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(Color32::from_black_alpha(backdrop))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_size(size - frame.total_margin().sum());
                let rect = ui.min_rect();
                let close = close_button(ui, language);
                self.icons.paint(
                    ui,
                    self.app,
                    super::icons::Size::List,
                    Rect::from_center_size(rect.left_top() + vec2(25., 26.), Vec2::splat(27.)),
                );
                let mut body = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                body.shrink_clip_rect(rect);
                notes.show(&mut body, language);
                close
            });
        let close = modal.inner;
        if !close.clicked() && !escape {
            return false;
        }
        ctx.request_repaint();
        if close.clicked_by(egui::PointerButton::Primary) {
            return true;
        }
        self.restore_focus = true;
        false
    }
}

fn close_button(ui: &mut Ui, language: Language) -> egui::Response {
    let center = ui.min_rect().right_top() + vec2(-26., 26.);
    let rect = Rect::from_center_size(center, Vec2::splat(theme::BUTTON_HEIGHT));
    let (button, ink) = BarButton::Standard.show(
        ui,
        rect,
        ui.scope_id().with("close"),
        language.text(Text::Close),
        Palette::of(ui.ctx()),
    );
    if let Some(color) = ink {
        paint_close_icon(ui.painter(), center, color);
    }
    button.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests;
