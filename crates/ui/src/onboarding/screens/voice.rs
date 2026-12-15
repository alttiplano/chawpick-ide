use app_i18n::{Language, Text};
use eframe::egui::{Ui, Vec2};

use crate::onboarding::flow::Step;
use crate::onboarding::layout;
use crate::onboarding::widgets::navigation;
use crate::theme::Palette;

pub fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let buttons = navigation::pair_width(ui, palette, language);
    layout::column_needs(ui, palette, language.text(Text::ChooseYourVoice), buttons)
}

/// The title sits where the language screen has it. The voices will fill the room below.
pub fn show(ui: &mut Ui, palette: &Palette, language: Language) -> Option<Step> {
    let column = ui.max_rect();
    let title = layout::title(ui, palette, language.text(Text::ChooseYourVoice), column.width());
    let group = layout::group(column, title.size().y);
    layout::show_title(ui, column, group.title_bottom, title);

    let back = navigation::back_button(ui, column, palette, language);
    let forward = navigation::continue_button(ui, column, palette, language);
    if back.clicked() {
        Some(Step::Back)
    } else {
        (forward.clicked() || navigation::enter_pressed(ui, None)).then_some(Step::Continue)
    }
}
