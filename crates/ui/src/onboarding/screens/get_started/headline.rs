use super::layout::HeadlineLayout;
use crate::onboarding::palette::Palette;
use crate::onboarding::scene::IntroState;
use crate::onboarding::style;
use eframe::egui::{Color32, Galley, Painter, Pos2, Rect, Role, Sense, Ui, WidgetInfo, epaint::TextShape, vec2};
use std::sync::Arc;

pub(super) fn paint_headline(ui: &mut Ui, headline: &HeadlineLayout, palette: &Palette, scale: f32, intro: IntroState) {
    ui.interact(headline.bounds, ui.scope_id().with("start_title"), Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Heading, true, headline.title));

    let painter = ui.painter();
    if intro.headline_line1 > 0.001 {
        let rise = (1.0 - intro.headline_line1) * style::START_HEADLINE_RISE * scale;
        let origin = Rect::from_center_size(headline.lead_center, headline.lead.size()).min + vec2(0.0, rise);
        paint_focus_text(
            painter,
            Arc::clone(&headline.lead),
            origin,
            palette.base.foreground.gamma_multiply(style::START_LEAD_OPACITY),
            intro.headline_line1,
            scale,
        );
    }
    if let (Some(emphasis), Some(center)) = (&headline.emphasis, headline.emphasis_center)
        && intro.headline_line2 > 0.001
    {
        let rise = (1.0 - intro.headline_line2) * style::START_HEADLINE_RISE * scale;
        let origin = Rect::from_center_size(center, emphasis.size()).min + vec2(0.0, rise);
        paint_focus_text(
            painter,
            Arc::clone(emphasis),
            origin,
            palette.base.foreground,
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
