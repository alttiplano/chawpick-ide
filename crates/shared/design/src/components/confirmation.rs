use crate::theme::{self, Accent, Palette};
use egui::{self, Response, Ui};

pub fn frame(ctx: &egui::Context) -> egui::Frame {
    let palette = Palette::of(ctx);
    egui::Frame::popup(&ctx.style_of(ctx.theme()))
        .inner_margin(20)
        .corner_radius(12)
        .fill(palette.background)
        .stroke((1., palette.control_pressed))
}

/// Returns the cancel and destructive actions in keyboard traversal order.
pub fn actions(ui: &mut Ui, cancel: &str, confirm: &str) -> [Response; 2] {
    let palette = Palette::of(ui.ctx());
    action_row(
        ui,
        cancel,
        confirm,
        palette.danger,
        palette.danger_pressed,
        palette.background,
    )
}

pub fn accent_actions(ui: &mut Ui, cancel: &str, confirm: &str) -> [Response; 2] {
    let accent = Accent::current(ui.ctx());
    let theme = ui.ctx().theme();
    let fill = accent.color(theme);
    let hover = fill.lerp_to_gamma(Palette::of(ui.ctx()).foreground, 0.1);
    action_row(ui, cancel, confirm, fill, hover, accent.on_color(theme))
}

fn action_row(
    ui: &mut Ui,
    cancel: &str,
    confirm: &str,
    fill: egui::Color32,
    highlight: egui::Color32,
    ink: egui::Color32,
) -> [Response; 2] {
    let palette = Palette::of(ui.ctx());
    ui.add_space(20.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = theme::BUTTON_GAP;
        let font = egui::TextStyle::Button.resolve(ui.style());
        let width = |label: &str| {
            ui.painter()
                .layout_no_wrap(label.into(), font.clone(), palette.foreground)
                .size()
                .x
                .ceil()
                + 2. * theme::BUTTON_PADDING
        };
        let cancel_width = width(cancel);
        let confirm_width = width(confirm);
        ui.add_space((ui.available_width() - cancel_width - confirm_width - theme::BUTTON_GAP - 1.).max(0.));
        let button = |ui: &mut Ui, label: &str, width, color| {
            ui.add(
                egui::Button::new(egui::RichText::new(label).color(color))
                    .min_size(egui::vec2(width, theme::BUTTON_HEIGHT))
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(theme::BUTTON_RADIUS),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
        };
        let cancel = button(ui, cancel, cancel_width, palette.foreground);
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = fill;
        widgets.hovered.weak_bg_fill = highlight;
        widgets.active.weak_bg_fill = highlight;
        [cancel, button(ui, confirm, confirm_width, ink)]
    })
    .inner
}

pub fn focus_ring(ui: &Ui, button: &Response) {
    if button.has_focus() && !button.clicked_by(egui::PointerButton::Primary) {
        ui.painter().rect_stroke(
            button.rect.expand(theme::FOCUS_RING_OFFSET),
            theme::BUTTON_RADIUS,
            (theme::FOCUS_RING, Palette::of(ui.ctx()).foreground),
            egui::StrokeKind::Inside,
        );
    }
}
