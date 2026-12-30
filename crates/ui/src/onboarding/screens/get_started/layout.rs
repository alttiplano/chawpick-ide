use crate::onboarding::components::navigation;
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::theme;
use app_i18n::{Language, Text};
use eframe::egui::{FontId, Galley, Pos2, Rect, Ui, Vec2, pos2, text::LayoutJob, vec2};
use std::sync::Arc;

struct HeroContext<'a> {
    frame: Rect,
    column: Rect,
    above: f32,
    scale: f32,
    show_mark: bool,
    language: Language,
    palette: &'a Palette,
}

/// Measured two-line headline geometry shared by entrance, idle and exit rendering.
pub(super) struct HeadlineLayout {
    pub title: &'static str,
    pub lead: Arc<Galley>,
    pub emphasis: Option<Arc<Galley>>,
    pub lead_center: Pos2,
    pub emphasis_center: Option<Pos2>,
    pub bounds: Rect,
}

/// Complete stationary geometry of the Get Started central content and safe exclusion zones.
pub(in crate::onboarding) struct Layout {
    pub scale: f32,
    pub mark: Option<(Pos2, f32)>,
    pub(super) headline: Option<HeadlineLayout>,
    pub button_center: Pos2,
    pub button_size: Vec2,
    pub show_back: bool,
    safe_zones: [Rect; 5],
    safe_zone_count: usize,
}

impl Layout {
    pub(in crate::onboarding) fn compute(
        ui: &Ui,
        frame: Rect,
        column: Rect,
        language: Language,
        palette: &Palette,
    ) -> Self {
        let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5);
        let show_back = column.height() >= style::START_HEIGHT + theme::BUTTON_GAP + navigation::HEIGHT
            && column.width() >= style::PICKER_MIN_WIDTH;
        let compact = frame.height() < 140.0 || frame.width() < 260.0;
        let show_mark = !compact && frame.height() >= 240.0 && frame.width() >= 360.0;

        let above = if show_back {
            navigation::top(column) - theme::BUTTON_GAP
        } else {
            frame.bottom() - 8.0
        };
        let label = language.text(Text::GetStarted);
        let measure = ui.painter().layout_no_wrap(
            label.to_owned(),
            FontId::proportional(theme::TEXT_SIZE + 1.0),
            palette.base.background,
        );
        let button_size = vec2(
            (measure.size().x + 74.0)
                .max(146.0)
                .min((frame.width() - 12.0).max(40.0)),
            style::START_HEIGHT,
        );

        let cx = frame.center().x;
        let (mark, headline, button_center) = if compact {
            let max_button_y = above - style::START_HEIGHT * 0.5;
            (None, None, pos2(cx, frame.center().y.min(max_button_y)))
        } else {
            compute_hero_stack(
                ui,
                HeroContext {
                    frame,
                    column,
                    above,
                    scale,
                    show_mark,
                    language,
                    palette,
                },
            )
        };

        let mut safe_zones = [Rect::NOTHING; 5];
        let mut safe_zone_count = 0usize;
        let mut push_zone = |rect: Rect| {
            if safe_zone_count < safe_zones.len() {
                safe_zones[safe_zone_count] = rect;
                safe_zone_count += 1;
            }
        };
        if let Some((center, side)) = mark {
            push_zone(Rect::from_center_size(center, Vec2::splat(side + 24.0 * scale)));
        }
        if let Some(h) = &headline {
            push_zone(h.bounds.expand2(vec2(26.0 * scale, 18.0 * scale)));
        }
        push_zone(Rect::from_center_size(button_center, button_size + vec2(32.0, 26.0)));
        if show_back {
            push_zone(navigation::back_bounds(ui, column, palette, language).expand(14.0));
        }
        // Keep decorative logos clear of the bottom-right audio/animation split button.
        let corner_w =
            2.0 * style::PLAYBACK_BUTTON_SIZE.x + style::PLAYBACK_BUTTON_GAP + 2.0 * style::PLAYBACK_BUTTON_INSET;
        let corner_h = style::PLAYBACK_BUTTON_SIZE.y + 2.0 * style::PLAYBACK_BUTTON_INSET;
        push_zone(Rect::from_min_max(
            frame.right_bottom() - vec2(corner_w + 10.0, corner_h + 10.0),
            frame.right_bottom(),
        ));

        Self {
            scale,
            mark,
            headline,
            button_center,
            button_size,
            show_back,
            safe_zones,
            safe_zone_count,
        }
    }

    pub(in crate::onboarding) fn safe_zones(&self) -> &[Rect] {
        &self.safe_zones[..self.safe_zone_count]
    }
}

fn compute_hero_stack(ui: &Ui, ctx: HeroContext<'_>) -> (Option<(Pos2, f32)>, Option<HeadlineLayout>, Pos2) {
    let HeroContext {
        frame,
        column,
        above,
        scale,
        show_mark,
        language,
        palette,
    } = ctx;
    let title = language.text(Text::StartHeadline);
    let (lead_text, emphasis_text) = match title.split_once('\n') {
        Some((lead, emphasis)) => (lead, Some(emphasis)),
        None => (title, None),
    };

    let mut lead_size = (style::START_TITLE_LEAD_SIZE * scale).max(15.0);
    let mut emphasis_size = (style::START_TITLE_EMPHASIS_SIZE * scale).max(19.0);
    let max_width = (frame.width() - 32.0).max(80.0);

    let (mut lead, mut emphasis) =
        layout_headline_pair(ui, lead_text, emphasis_text, lead_size, emphasis_size, palette);
    let widest = lead.size().x.max(emphasis.as_ref().map_or(0.0, |g| g.size().x));
    if widest > max_width {
        let shrink = max_width / widest;
        lead_size = (lead_size * shrink).max(12.0);
        emphasis_size = (emphasis_size * shrink).max(15.0);
        (lead, emphasis) = layout_headline_pair(ui, lead_text, emphasis_text, lead_size, emphasis_size, palette);
    }

    let mark_side = if show_mark { (52.0 * scale).max(28.0) } else { 0.0 };
    let mut mark_gap = if show_mark {
        (20.0 * scale).clamp(10.0, 28.0)
    } else {
        0.0
    };
    let line_gap = if emphasis.is_some() {
        (style::START_TITLE_LINE_GAP * scale).max(2.0)
    } else {
        0.0
    };
    let mut button_gap = (24.0 * scale).clamp(12.0, 32.0);

    let available = (above - column.top()).max(style::START_HEIGHT);
    let headline_height = |lead: &Galley, emphasis: &Option<Arc<Galley>>| {
        lead.size().y + emphasis.as_ref().map_or(0.0, |g| line_gap + g.size().y)
    };
    let mut text_h = headline_height(&lead, &emphasis);
    let total = mark_side + mark_gap + text_h + button_gap + style::START_HEIGHT;
    if total > available {
        let excess = total - available;
        let spare_button = (button_gap - 10.0).max(0.0);
        let take_button = spare_button.min(excess);
        button_gap -= take_button;
        let rem = excess - take_button;
        if show_mark && rem > 0.0 {
            let spare_mark = (mark_gap - 8.0).max(0.0);
            mark_gap -= spare_mark.min(rem);
        }
        let max_text_h = (available - mark_side - mark_gap - button_gap - style::START_HEIGHT).max(24.0);
        if text_h > max_text_h {
            let shrink = (max_text_h / text_h).clamp(0.55, 1.0);
            lead_size = (lead_size * shrink).max(11.0);
            emphasis_size = (emphasis_size * shrink).max(13.0);
            (lead, emphasis) = layout_headline_pair(ui, lead_text, emphasis_text, lead_size, emphasis_size, palette);
            text_h = headline_height(&lead, &emphasis);
        }
    }

    let stack_h = mark_side + mark_gap + text_h + button_gap + style::START_HEIGHT;
    let cx = frame.center().x;
    let optical_center_y = frame.center().y - 24.0 * scale;
    let max_top = (above - stack_h).max(column.top());
    let stack_top = (optical_center_y - stack_h * 0.5).clamp(column.top(), max_top);

    let mark = show_mark.then(|| (pos2(cx, stack_top + mark_side * 0.5), mark_side));
    let headline_top = stack_top + mark_side + mark_gap;
    let lead_center = pos2(cx, headline_top + lead.size().y * 0.5);
    let emphasis_center = emphasis
        .as_ref()
        .map(|g| pos2(cx, headline_top + lead.size().y + line_gap + g.size().y * 0.5));
    let lead_rect = Rect::from_center_size(lead_center, lead.size());
    let bounds = match (&emphasis, emphasis_center) {
        (Some(g), Some(center)) => lead_rect.union(Rect::from_center_size(center, g.size())),
        _ => lead_rect,
    };
    let button_y =
        (headline_top + text_h + button_gap + style::START_HEIGHT * 0.5).min(above - style::START_HEIGHT * 0.5);

    (
        mark,
        Some(HeadlineLayout {
            title,
            lead,
            emphasis,
            lead_center,
            emphasis_center,
            bounds,
        }),
        pos2(cx, button_y),
    )
}

fn layout_headline_pair(
    ui: &Ui,
    lead_text: &str,
    emphasis_text: Option<&str>,
    lead_size: f32,
    emphasis_size: f32,
    palette: &Palette,
) -> (Arc<Galley>, Option<Arc<Galley>>) {
    let lead_color = palette.base.foreground.gamma_multiply(style::START_LEAD_OPACITY);
    let lead_job = LayoutJob::simple_singleline(lead_text.to_owned(), FontId::proportional(lead_size), lead_color);
    let lead = ui.painter().layout_job(lead_job);
    let emphasis = emphasis_text.map(|text| {
        let mut job = LayoutJob::simple_singleline(
            text.to_owned(),
            FontId::proportional(emphasis_size),
            palette.base.foreground,
        );
        if let Some(section) = job.sections.first_mut() {
            section.format.italics = true;
        }
        ui.painter().layout_job(job)
    });
    (lead, emphasis)
}
