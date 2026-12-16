use std::sync::Arc;

use app_i18n::{Language, Text};
use eframe::egui::epaint::TextShape;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Color32, FontId, Galley, Key, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};

use super::super::flow::Step;
use super::super::widgets::bg_onboarding::IntroState;
use super::super::widgets::navigation;
use crate::theme::{self, Palette};

const HEADLINE_RISE: f32 = 10.0;
const BUTTON_RISE: f32 = 12.0;
const EXIT_HEADLINE_RISE: f32 = 12.0;
const LEAD_OPACITY: f32 = 0.86;

struct HeroContext<'a> {
    frame: Rect,
    column: Rect,
    above: f32,
    scale: f32,
    show_mark: bool,
    language: Language,
    palette: &'a Palette,
}

struct ButtonVisual {
    alpha: f32,
    hovered: bool,
    focused: bool,
    arrow_progress: f32,
}

/// Measured two-line headline geometry shared by entrance, idle and exit rendering.
pub struct HeadlineLayout {
    pub title: &'static str,
    pub lead: Arc<Galley>,
    pub emphasis: Option<Arc<Galley>>,
    pub lead_center: Pos2,
    pub emphasis_center: Option<Pos2>,
    pub bounds: Rect,
}

/// Complete stationary geometry of the Get Started central content and safe exclusion zones.
pub struct Layout {
    pub scale: f32,
    pub mark: Option<(Pos2, f32)>,
    pub headline: Option<HeadlineLayout>,
    pub button_center: Pos2,
    pub button_size: Vec2,
    pub show_back: bool,
    safe_zones: [Rect; 5],
    safe_zone_count: usize,
}

impl Layout {
    pub fn compute(ui: &Ui, frame: Rect, column: Rect, language: Language, palette: &Palette) -> Self {
        let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5);
        let show_back = column.height() >= theme::START_HEIGHT + theme::BUTTON_GAP + navigation::HEIGHT
            && column.width() >= theme::PICKER_MIN_WIDTH;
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
            palette.background,
        );
        let button_size = vec2(
            (measure.size().x + 74.0)
                .max(146.0)
                .min((frame.width() - 12.0).max(40.0)),
            theme::START_HEIGHT,
        );

        let cx = frame.center().x;
        let (mark, headline, button_center) = if compact {
            let max_button_y = above - theme::START_HEIGHT * 0.5;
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
            2.0 * theme::PLAYBACK_BUTTON_SIZE.x + theme::PLAYBACK_BUTTON_GAP + 2.0 * theme::PLAYBACK_BUTTON_INSET;
        let corner_h = theme::PLAYBACK_BUTTON_SIZE.y + 2.0 * theme::PLAYBACK_BUTTON_INSET;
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

    pub fn safe_zones(&self) -> &[Rect] {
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

    let mut lead_size = (theme::START_TITLE_LEAD_SIZE * scale).max(15.0);
    let mut emphasis_size = (theme::START_TITLE_EMPHASIS_SIZE * scale).max(19.0);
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
        (theme::START_TITLE_LINE_GAP * scale).max(2.0)
    } else {
        0.0
    };
    let mut button_gap = (24.0 * scale).clamp(12.0, 32.0);

    let available = (above - column.top()).max(theme::START_HEIGHT);
    let headline_height = |lead: &Galley, emphasis: &Option<Arc<Galley>>| {
        lead.size().y + emphasis.as_ref().map_or(0.0, |g| line_gap + g.size().y)
    };
    let mut text_h = headline_height(&lead, &emphasis);
    let total = mark_side + mark_gap + text_h + button_gap + theme::START_HEIGHT;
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
        let max_text_h = (available - mark_side - mark_gap - button_gap - theme::START_HEIGHT).max(24.0);
        if text_h > max_text_h {
            let shrink = (max_text_h / text_h).clamp(0.55, 1.0);
            lead_size = (lead_size * shrink).max(11.0);
            emphasis_size = (emphasis_size * shrink).max(13.0);
            (lead, emphasis) = layout_headline_pair(ui, lead_text, emphasis_text, lead_size, emphasis_size, palette);
            text_h = headline_height(&lead, &emphasis);
        }
    }

    let stack_h = mark_side + mark_gap + text_h + button_gap + theme::START_HEIGHT;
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
        (headline_top + text_h + button_gap + theme::START_HEIGHT * 0.5).min(above - theme::START_HEIGHT * 0.5);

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
    let lead_color = palette.foreground.gamma_multiply(LEAD_OPACITY);
    let lead_job = LayoutJob::simple_singleline(lead_text.to_owned(), FontId::proportional(lead_size), lead_color);
    let lead = ui.painter().layout_job(lead_job);
    let emphasis = emphasis_text.map(|text| {
        let mut job =
            LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(emphasis_size), palette.foreground);
        if let Some(section) = job.sections.first_mut() {
            section.format.italics = true;
        }
        ui.painter().layout_job(job)
    });
    (lead, emphasis)
}

pub fn show(
    ui: &mut Ui,
    layout: &Layout,
    column: Rect,
    language: Language,
    palette: &Palette,
    animate: bool,
    intro: IntroState,
) -> Option<Step> {
    if let Some(headline) = &layout.headline {
        paint_headline(ui, headline, palette, layout.scale, intro);
    }
    let start = start_button(ui, layout, language, palette, animate, intro.button);
    let back = layout.show_back && navigation::back_button(ui, column, palette, language).clicked();
    if back || ui.is_enabled() && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        Some(Step::Back)
    } else if start {
        Some(Step::Continue)
    } else {
        None
    }
}

/// Paints the departing Get Started headline (0-300 ms) and controls (0-150 ms) without interactive widgets.
pub fn paint_exit(ui: &Ui, layout: &Layout, column: Rect, language: Language, palette: &Palette, elapsed: f32) {
    if let Some(headline) = &layout.headline
        && elapsed < theme::START_EXIT_HEADLINE_END
    {
        let p = ease_out_cubic((elapsed / theme::START_EXIT_HEADLINE_END).clamp(0.0, 1.0));
        let alpha = 1.0 - p;
        let lift = -EXIT_HEADLINE_RISE * layout.scale * p;
        let painter = ui.painter();
        let lead_origin = Rect::from_center_size(headline.lead_center, headline.lead.size()).min + vec2(0.0, lift);
        painter.add(
            TextShape::new(
                lead_origin,
                Arc::clone(&headline.lead),
                palette.foreground.gamma_multiply(LEAD_OPACITY),
            )
            .with_opacity_factor(alpha),
        );
        if let (Some(emphasis), Some(center)) = (&headline.emphasis, headline.emphasis_center) {
            let origin = Rect::from_center_size(center, emphasis.size()).min + vec2(0.0, lift);
            painter.add(TextShape::new(origin, Arc::clone(emphasis), palette.foreground).with_opacity_factor(alpha));
        }
    }

    if elapsed < theme::START_EXIT_CONTROLS_END {
        let p = ease_out_cubic((elapsed / theme::START_EXIT_CONTROLS_END).clamp(0.0, 1.0));
        let alpha = 1.0 - p;
        let rect = Rect::from_center_size(layout.button_center, layout.button_size);
        paint_start_visual(
            ui,
            rect,
            language,
            palette,
            ButtonVisual {
                alpha,
                hovered: false,
                focused: false,
                arrow_progress: 0.0,
            },
        );
        if layout.show_back {
            navigation::paint_back_faded(ui, column, palette, language, alpha);
        }
    }
}

fn paint_headline(ui: &mut Ui, headline: &HeadlineLayout, palette: &Palette, scale: f32, intro: IntroState) {
    ui.interact(headline.bounds, ui.scope_id().with("start_title"), Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Heading, true, headline.title));

    let painter = ui.painter();
    if intro.headline_line1 > 0.001 {
        let rise = (1.0 - intro.headline_line1) * HEADLINE_RISE * scale;
        let origin = Rect::from_center_size(headline.lead_center, headline.lead.size()).min + vec2(0.0, rise);
        paint_focus_text(
            painter,
            Arc::clone(&headline.lead),
            origin,
            palette.foreground.gamma_multiply(LEAD_OPACITY),
            intro.headline_line1,
            scale,
        );
    }
    if let (Some(emphasis), Some(center)) = (&headline.emphasis, headline.emphasis_center)
        && intro.headline_line2 > 0.001
    {
        let rise = (1.0 - intro.headline_line2) * HEADLINE_RISE * scale;
        let origin = Rect::from_center_size(center, emphasis.size()).min + vec2(0.0, rise);
        paint_focus_text(
            painter,
            Arc::clone(emphasis),
            origin,
            palette.foreground,
            intro.headline_line2,
            scale,
        );
    }
}

fn paint_focus_text(painter: &Painter, galley: Arc<Galley>, origin: Pos2, color: Color32, progress: f32, scale: f32) {
    let shape = TextShape::new(origin, galley, color);
    // Reuse onboarding's lightweight 4-tap soft-focus approximation while entering, then draw crisp text at rest.
    let blur = progress * (1.0 - progress) * 0.80;
    if blur > 0.005 {
        let r = (2.0 * (1.0 - progress) * scale).max(0.5);
        for offset in [vec2(-r, 0.0), vec2(r, 0.0), vec2(0.0, -r), vec2(0.0, r)] {
            let mut sample = shape.clone();
            sample.pos += offset;
            painter.add(sample.with_opacity_factor(blur * 0.25));
        }
        painter.add(shape.with_opacity_factor((progress - blur * 0.65).max(0.0)));
    } else {
        painter.add(shape.with_opacity_factor(progress));
    }
}

fn start_button(
    ui: &mut Ui,
    layout: &Layout,
    language: Language,
    palette: &Palette,
    animate: bool,
    progress: f32,
) -> bool {
    let label = language.text(Text::GetStarted);
    let rise = (1.0 - progress) * BUTTON_RISE * layout.scale.min(1.0);
    let button = Rect::from_center_size(layout.button_center, layout.button_size).translate(vec2(0.0, rise));
    let enter = ui.is_enabled() && navigation::enter_pressed(ui, None);
    let id = ui.scope_id().with("get_started");
    let focused = ui.memory(|m| m.has_focus(id));
    let sense = if progress > 0.001 || focused {
        Sense::click()
    } else {
        Sense::hover()
    };
    let start = ui.interact(button, id, sense);
    let start = if sense.senses_click() {
        start.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        start
    };
    start.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    ui.ctx().accesskit_node_builder(start.id, |node| {
        node.set_description(language.text(Text::OpensBrowser));
    });

    let alpha = if start.has_focus() { 1.0 } else { progress };
    if alpha <= 0.001 {
        return start.clicked() || enter;
    }

    let hovered = start.hovered() || start.is_pointer_button_down_on();
    let arrow = if animate {
        ui.ctx()
            .animate_bool_with_time(start.id.with("arrow"), start.hovered(), theme::START_ARROW_SECONDS)
    } else {
        f32::from(start.hovered())
    };
    paint_start_visual(
        ui,
        button,
        language,
        palette,
        ButtonVisual {
            alpha,
            hovered,
            focused: start.has_focus(),
            arrow_progress: arrow,
        },
    );
    start.clicked() || enter
}

fn paint_start_visual(ui: &Ui, button: Rect, language: Language, palette: &Palette, visual: ButtonVisual) {
    let ButtonVisual {
        alpha,
        hovered,
        focused,
        arrow_progress,
    } = visual;
    if alpha <= 0.001 {
        return;
    }
    let fill = (if hovered { palette.hover } else { palette.foreground }).gamma_multiply(alpha);
    let ink = palette.background.gamma_multiply(alpha);
    let label = language.text(Text::GetStarted);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(theme::TEXT_SIZE + 1.0), ink);

    let painter = ui.painter();
    let radius = button.height() * 0.5;
    painter.rect_filled(button, radius, fill);
    if focused {
        painter.rect_stroke(
            button.expand(theme::FOCUS_RING_OFFSET),
            radius + theme::FOCUS_RING_OFFSET,
            Stroke::new(theme::FOCUS_RING, palette.foreground),
            StrokeKind::Outside,
        );
    }
    let visual_center = button.center();
    let left = visual_center - vec2((text.size().x + 24.0) / 2.0, text.size().y / 2.0);
    let pivot = pos2(left.x + text.size().x + 18.0, visual_center.y);
    let rotation = egui::emath::Rot2::from_angle(-std::f32::consts::FRAC_PI_4 * arrow_progress);
    let tip = pivot + rotation * vec2(7.0, 0.0);
    painter.galley(left, text, ink);
    let stroke = Stroke::new(theme::BUTTON_ICON_STROKE, ink);
    for offset in [vec2(-14.0, 0.0), vec2(-5.0, -5.0), vec2(-5.0, 5.0)] {
        painter.line_segment([tip + rotation * offset, tip], stroke);
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}
