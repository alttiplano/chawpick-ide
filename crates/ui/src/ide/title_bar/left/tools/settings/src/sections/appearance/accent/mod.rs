use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::AccentChoice;
use egui::{CursorIcon, Role, Sense, StrokeKind, TextStyle, Ui, WidgetInfo, vec2};

pub(in crate::sections) fn choose(ui: &mut Ui, lang: Language, current: &mut AccentChoice) -> bool {
    let before = *current;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.spacing_mut().interact_size.y = 32.;
        for (choice, accent, key) in [
            (AccentChoice::Orange, Accent::Orange, Text::AccentOrange),
            (AccentChoice::Green, Accent::Green, Text::AccentGreen),
            (AccentChoice::Blue, Accent::Blue, Text::AccentBlue),
            (AccentChoice::Fuchsia, Accent::Fuchsia, Text::AccentFuchsia),
        ] {
            if color_button(ui, lang.text(key), accent, *current == choice) {
                *current = choice;
            }
        }
    });
    *current != before
}

fn color_button(ui: &mut Ui, label: &str, accent: Accent, selected: bool) -> bool {
    const PADDING: f32 = 12.;
    const RADIUS: f32 = 7.;
    const GAP: f32 = 8.;
    let ink = Palette::of(ui.ctx()).foreground;
    let color = accent.color(ui.ctx().theme());
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), TextStyle::Button.resolve(ui.style()), ink);
    let width = 2. * (PADDING + RADIUS) + GAP + text.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, ui.spacing().interact_size.y), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, response.enabled(), selected, label));

    let painter = ui.painter();
    if selected || response.hovered() {
        let tint = if selected { 0.20 } else { 0.10 };
        painter.rect_filled(rect, 7, color.gamma_multiply(tint));
    }
    if selected {
        painter.rect_stroke(rect, 7, (1., color.gamma_multiply(0.55)), StrokeKind::Inside);
    }
    if response.has_focus() {
        painter.rect_stroke(rect.expand(2.), 9, (2., color), StrokeKind::Outside);
    }
    let center = rect.left_center() + vec2(PADDING + RADIUS, 0.);
    painter.circle_filled(center, RADIUS, color);
    painter.galley(center + vec2(RADIUS + GAP, -text.size().y / 2.), text, ink);
    response.clicked()
}
