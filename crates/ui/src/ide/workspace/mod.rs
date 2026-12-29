use app_i18n::{Language, Text};
use app_preferences::ExplorerSide;
use eframe::egui;

pub(super) fn show(
    ui: &mut egui::Ui,
    selected: Option<&str>,
    language: Language,
    explorer_side: ExplorerSide,
) -> egui::Rect {
    let text = match selected {
        Some(item) => format!("{item} is open"),
        None => language
            .text(match explorer_side {
                ExplorerSide::Right => Text::PickItemLeft,
                ExplorerSide::Left => Text::PickItemRight,
            })
            .to_owned(),
    };
    egui::CentralPanel::default()
        .show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).heading()).selectable(false));
            });
        })
        .response
        .rect
}

pub(super) fn companion(
    ui: &egui::Ui,
    bounds: egui::Rect,
    pet: &app_preferences::Pet,
    motion: app_design::motion::MotionPreference,
) {
    use app_design::components::companion::Sprite;
    use app_preferences::Companion;
    let sprite = match pet.companion {
        Companion::None => return,
        Companion::Pixel => Sprite::Pixel,
        Companion::Orbit => Sprite::Orbit,
    };
    if bounds.width() < 100. || bounds.height() < 120. {
        return;
    }
    let center = bounds.right_bottom() - egui::vec2(52., 62.);
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(76.));
    let color = crate::app::accent(pet.color).color(ui.ctx().theme());
    sprite.paint(
        ui,
        rect,
        color,
        pet.follow && motion == app_design::motion::MotionPreference::Normal,
    );
    if !pet.name.is_empty() {
        ui.painter().with_clip_rect(bounds.intersect(ui.clip_rect())).text(
            rect.right_bottom(),
            egui::Align2::RIGHT_TOP,
            &pet.name,
            egui::FontId::proportional(13.),
            app_design::theme::Palette::of(ui.ctx()).muted,
        );
    }
}
