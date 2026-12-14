use app_i18n::{Language, Text};
use eframe::egui;

pub struct UpdateOffer {
    pub app_name: String,
    pub current_version: String,
    pub new_version: String,
    pub release_url: String,
}

impl UpdateOffer {
    pub fn fake() -> Self {
        Self {
            app_name: app_brand::DISPLAY_NAME.to_owned(),
            current_version: app_brand::VERSION.to_owned(),
            new_version: "0.0.2".to_owned(),
            release_url: format!("https://github.com/{}/releases", app_brand::GITHUB_REPO),
        }
    }
}

pub enum UpdateChoice {
    Later,
    UpdateAndRestart,
}

/// The caller uses the modal layer to keep window controls above the backdrop.
pub fn show(ctx: &egui::Context, offer: &UpdateOffer, language: Language) -> egui::ModalResponse<Option<UpdateChoice>> {
    egui::Modal::new(egui::Id::unique("update_dialog")).show(ctx, |ui| {
        let mut choice = None;
        ui.set_width(320.0);
        ui.heading(language.text_with(Text::UpdateTitle, &[("app", &offer.app_name)]));
        ui.add_space(8.0);
        ui.label(egui::RichText::new(format!("{} → {}", offer.current_version, offer.new_version)).size(18.0));
        ui.hyperlink_to(language.text(Text::WhatsNew), &offer.release_url);
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            if ui.button(language.text(Text::UpdateAndRestart)).clicked() {
                choice = Some(UpdateChoice::UpdateAndRestart);
            }
            if ui.button(language.text(Text::Later)).clicked() {
                choice = Some(UpdateChoice::Later);
            }
        });
        choice
    })
}
