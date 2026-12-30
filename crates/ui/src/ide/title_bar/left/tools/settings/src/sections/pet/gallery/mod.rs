use app_design::{
    components::companion::Sprite,
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use app_preferences::{AccentChoice, Companion, Pet};
use egui::{Align2, FontId, Rect, Role, Sense, StrokeKind, Ui, Vec2, WidgetInfo, vec2};

pub(super) fn show(ui: &mut Ui, lang: Language, pet: &mut Pet) {
    let p = Palette::of(ui.ctx());
    let color = match pet.color {
        AccentChoice::Blue => Accent::Blue,
        AccentChoice::Green => Accent::Green,
        AccentChoice::Fuchsia => Accent::Fuchsia,
        AccentChoice::Orange => Accent::Orange,
    }
    .color(ui.ctx().theme());
    let width = ((ui.available_width() - 20.) / 3.).min(178.);
    ui.horizontal(|ui| {
        for (kind, sprite, label) in [
            (Companion::None, None, lang.text(Text::NoPet)),
            (Companion::Pixel, Some(Sprite::Pixel), "Pixel"),
            (Companion::Orbit, Some(Sprite::Orbit), "Orbit"),
        ] {
            let selected = kind == pet.companion;
            let (rect, button) = ui.allocate_exact_size(vec2(width, 130.), Sense::click());
            button.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
            ui.painter().rect_filled(rect, 10, p.control_hover);
            let edge = if selected {
                Accent::of(ui.ctx())
            } else if button.hovered() || button.has_focus() {
                p.muted
            } else {
                p.control_pressed
            };
            ui.painter().rect_stroke(rect, 10, (1.5, edge), StrokeKind::Inside);
            let center = rect.center() - vec2(0., 12.);
            if let Some(sprite) = sprite {
                sprite.paint(
                    ui,
                    Rect::from_center_size(center, Vec2::splat(88_f32.min(width))),
                    color,
                    false,
                );
            } else {
                ui.painter().circle_stroke(center, 15., (2., p.muted));
                ui.painter()
                    .line_segment([center - vec2(10., 10.), center + vec2(10., 10.)], (2., p.muted));
            }
            ui.painter().text(
                rect.center_bottom() - vec2(0., 9.),
                Align2::CENTER_BOTTOM,
                label,
                FontId::proportional(15.),
                p.foreground,
            );
            if button.clicked() {
                pet.companion = kind;
            }
        }
    });
}
