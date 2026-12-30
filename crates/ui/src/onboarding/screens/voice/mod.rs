mod carousel;

pub(in crate::onboarding) use carousel::{Ask, Carousel, Choices, Signals};

use app_i18n::{Language, Text};
use eframe::egui::{Ui, Vec2, pos2, vec2};

use crate::onboarding::components::navigation;
use crate::onboarding::flow::Step;
use crate::onboarding::layout;
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use carousel::Layout;

pub(in crate::onboarding) fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let width = navigation::pair_width(ui, palette, language);
    let title = layout::title(ui, palette, language.text(Text::ChooseYourVoice), width);
    let carousel = Layout::min_height(ui, language) + style::PICKER_MIN_GAP;
    vec2(width, title.size().y + carousel + navigation::HEIGHT)
}

/// Centers the title and the carousel in the column, over Back and Continue.
pub(in crate::onboarding) fn show(
    ui: &mut Ui,
    palette: &Palette,
    language: Language,
    carousel: &mut Carousel,
    signals: Signals,
) -> (Option<Step>, Option<Ask>) {
    let column = ui.max_rect();
    let title = layout::title(ui, palette, language.text(Text::ChooseYourVoice), column.width());
    let above = navigation::top(column) - style::PICKER_MIN_GAP;
    let room = vec2(column.width(), above - column.top() - title.size().y);
    let mut layout = Layout::new(ui, language, room);
    // The gap over the marks raises the rest and leaves the marks in place, as if the group were
    // centered without it. It rises further only when it would crowd the buttons.
    let height = title.size().y + layout.gap + layout.height;
    let top = (column.center().y - (height + layout.lift) / 2.0)
        .min(above - height)
        .max(column.top());
    let title_bottom = top + title.size().y;
    layout.top = pos2(column.center().x, title_bottom + layout.gap);
    let (voices, ask) = carousel.show(ui, &layout, palette, language, signals);
    layout::show_title(ui, column, title_bottom, title);

    let back = navigation::back_button(ui, column, palette, language);
    let forward = navigation::continue_button(ui, column, palette, language);
    let step = if back.clicked() {
        Some(Step::Back)
    } else {
        // Enter accepts the voice from the carousel too.
        (forward.clicked() || navigation::enter_pressed(ui, Some(voices.id))).then_some(Step::Continue)
    };
    (step, ask)
}
