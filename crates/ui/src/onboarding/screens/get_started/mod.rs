mod button;
mod headline;
mod layout;

use button::{ButtonVisual, paint_start_visual, start_button};
use headline::paint_headline;
pub(in crate::onboarding) use layout::Layout;

use std::sync::Arc;

use app_i18n::Language;
use eframe::egui::epaint::TextShape;
use eframe::egui::{self, Key, Rect, Ui, vec2};

use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use crate::onboarding::{
    components::{
        audio_controls::{self, Playback, Spot, Toggled},
        navigation,
    },
    flow::Step,
    layout as onboarding_layout,
    scene::{FullSceneOptions, IntroState, Logos, Scene},
};
use app_design::motion::{MotionPreference, ease_out_cubic};

pub(in crate::onboarding) fn show(
    scene: &mut Scene,
    ui: &mut egui::Ui,
    palette: &Palette,
    language: Language,
    playback: Playback,
    motion: MotionPreference,
) -> (Option<Step>, Option<Toggled>) {
    onboarding_layout::full(
        ui,
        &mut scene.border,
        palette,
        language,
        |ui, frame, column| {
            let animate = motion == MotionPreference::Normal && !playback.animation_paused;
            let hero = Layout::compute(ui, frame, column, language, palette);
            let logos = scene.artwork.get_or_insert_with(|| {
                let frac = scene.pending_expand_left.take().and_then(|split_left| {
                    let delta = (split_left - frame.left()).max(0.0);
                    if delta > 1.0 {
                        scene.manta.shift_origin_left(delta);
                        Some(delta / frame.width().max(1.0))
                    } else {
                        None
                    }
                });
                Logos::new(ui.ctx(), frac)
            });
            let intro = logos.update(ui, frame, animate);
            scene.manta.set_show_label(false);
            scene.manta.paint_full_scene(
                ui,
                frame,
                palette,
                playback.animation_paused,
                motion,
                FullSceneOptions {
                    reveal_left: intro.reveal_left,
                    veil_opacity: intro.veil_opacity,
                    wave_progress: intro.wave_progress,
                },
            );
            if intro.divider_alpha > 0.002 {
                onboarding_layout::paint_divider(ui, frame, intro.reveal_left, intro.divider_alpha, palette);
            }
            logos.paint(ui, frame, palette, hero.mark, hero.safe_zones());
            show_content(ui, &hero, column, language, palette, animate, intro)
        },
        |ui, frame, slot| {
            let fits = frame.width() >= 260.0 && frame.height() >= 140.0;
            let spot = fits.then_some(Spot::Corner(frame)).or(slot.map(Spot::TitleBar));
            audio_controls::show(ui, spot, palette, language, playback, motion)
        },
    )
}
fn show_content(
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
    let start = start_button(ui, layout, language, palette, animate, intro);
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
pub(in crate::onboarding) fn paint_exit(
    ui: &Ui,
    layout: &Layout,
    column: Rect,
    language: Language,
    palette: &Palette,
    elapsed: f32,
) {
    if let Some(headline) = &layout.headline
        && elapsed < style::START_EXIT_HEADLINE_END
    {
        let p = ease_out_cubic((elapsed / style::START_EXIT_HEADLINE_END).clamp(0.0, 1.0));
        let alpha = 1.0 - p;
        let lift = -style::START_EXIT_HEADLINE_RISE * layout.scale * p;
        let painter = ui.painter();
        let lead_origin = Rect::from_center_size(headline.lead_center, headline.lead.size()).min + vec2(0.0, lift);
        painter.add(
            TextShape::new(
                lead_origin,
                Arc::clone(&headline.lead),
                palette.base.foreground.gamma_multiply(style::START_LEAD_OPACITY),
            )
            .with_opacity_factor(alpha),
        );
        if let (Some(emphasis), Some(center)) = (&headline.emphasis, headline.emphasis_center) {
            let origin = Rect::from_center_size(center, emphasis.size()).min + vec2(0.0, lift);
            painter
                .add(TextShape::new(origin, Arc::clone(emphasis), palette.base.foreground).with_opacity_factor(alpha));
        }
    }

    if elapsed < style::START_EXIT_CONTROLS_END {
        let p = ease_out_cubic((elapsed / style::START_EXIT_CONTROLS_END).clamp(0.0, 1.0));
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
                reflection: None,
            },
        );
        if layout.show_back {
            navigation::paint_back_faded(ui, column, palette, language, alpha);
        }
    }
}
