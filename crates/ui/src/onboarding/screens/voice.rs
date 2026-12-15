mod carousel;

pub use carousel::{Ask, Carousel};

use app_i18n::{Language, Text};
use eframe::egui::{Ui, Vec2, pos2, vec2};

use crate::onboarding::flow::Step;
use crate::onboarding::layout;
use crate::onboarding::widgets::navigation;
use crate::theme::{self, MotionPreference, Palette};
use carousel::Layout;

pub fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let width = navigation::pair_width(ui, palette, language);
    let title = layout::title(ui, palette, language.text(Text::ChooseYourVoice), width);
    let carousel = Layout::min_height(ui, language) + theme::PICKER_MIN_GAP;
    vec2(width, title.size().y + carousel + navigation::HEIGHT)
}

/// Centers the title and the carousel in the column, over Back and Continue. `speaking` tells whether
/// a voice plays.
pub fn show(
    ui: &mut Ui,
    palette: &Palette,
    language: Language,
    carousel: &mut Carousel,
    speaking: bool,
    motion: MotionPreference,
) -> (Option<Step>, Option<Ask>) {
    let column = ui.max_rect();
    let title = layout::title(ui, palette, language.text(Text::ChooseYourVoice), column.width());
    let above = navigation::top(column) - theme::PICKER_MIN_GAP;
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
    let (voices, ask) = carousel.show(ui, &layout, palette, language, speaking, motion);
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
