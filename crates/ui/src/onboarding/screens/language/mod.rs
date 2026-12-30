mod flags;
mod picker;

pub(in crate::onboarding) use picker::Picker;

use app_i18n::{Language, Text};
use eframe::egui::{Ui, Vec2};

use crate::onboarding::components::navigation;
use crate::onboarding::flow::Step;
use crate::onboarding::layout;
use crate::onboarding::palette::Palette;
use app_design::motion::MotionPreference;

pub(in crate::onboarding) fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let button = navigation::single_width(ui, palette, language);
    layout::column_needs(ui, palette, language.text(Text::ChooseYourLanguage), button)
}

/// Centers the title and the wheel in the column, and puts Continue in its bottom-right corner.
pub(in crate::onboarding) fn show(
    ui: &mut Ui,
    palette: &Palette,
    language: Language,
    picker: &mut Picker,
    motion: MotionPreference,
) -> Option<Step> {
    let column = ui.max_rect();
    let title = |ui: &Ui, language: Language| {
        let text = language.text(Text::ChooseYourLanguage);
        layout::title(ui, palette, text, column.width())
    };
    let group = layout::group(column, title(ui, language).size().y);
    let (selected, wheel) = picker.show(ui, group.selector, palette, language, motion);
    let title = title(ui, selected);
    layout::show_title(ui, column, group.title_bottom, title);

    let forward = navigation::continue_button(ui, column, palette, selected);
    // Enter accepts the shown language from the wheel too.
    (forward.clicked() || navigation::enter_pressed(ui, Some(wheel.id))).then_some(Step::Continue)
}
