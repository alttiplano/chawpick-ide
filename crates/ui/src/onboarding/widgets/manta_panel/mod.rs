mod control;
mod mask;
mod math;
mod paint;
mod simulation;
mod swimmer;

use std::time::{Duration, Instant};

use app_i18n::Language;
use eframe::egui::{Rect, TextureHandle, TextureOptions, TextureWrapMode, Theme, Ui};

use crate::theme::Palette;

use paint::PaintBuffers;
use simulation::{FIXED_STEP, Simulation, UpdateResult};

// ----------------------------- MARK: Constants

/// Adaptive frame-rate budget matching `bg-manta/engine/engine.ts`.
const FASTEST_INTERVAL: f64 = FIXED_STEP;
const SLOWEST_INTERVAL: f64 = 1.0 / 15.0;
const FRAME_BUDGET: f64 = 0.25;

// ----------------------------- MARK: Manta panel

#[derive(Clone, Copy, PartialEq)]
struct CacheKey {
    water: Rect,
    theme: Theme,
    ppp_bits: u32,
}

/// Persistent animated manta panel owned by onboarding across resizes, zoom and theme changes.
pub struct MantaPanel {
    simulation: Simulation,
    buffers: PaintBuffers,
    glow_texture: Option<TextureHandle>,
    cache_key: Option<CacheKey>,
    next_frame_at: Option<f64>,
    smoothed_cost: f64,
    frame_interval: f64,
}

impl MantaPanel {
    pub fn new() -> Self {
        Self::from_simulation(Simulation::new())
    }

    #[cfg(test)]
    pub fn with_seed(seed: u64) -> Self {
        Self::from_simulation(Simulation::with_seed(seed))
    }

    fn from_simulation(simulation: Simulation) -> Self {
        Self {
            simulation,
            buffers: PaintBuffers::new(),
            glow_texture: None,
            cache_key: None,
            next_frame_at: None,
            smoothed_cost: 0.0,
            frame_interval: FASTEST_INTERVAL,
        }
    }

    /// Steps and paints the water, ambient light, specks and contour sheet inside `water`.
    /// Suspends simulation and timed repaints whenever paused, reduced, hidden, minimized or collapsed.
    pub fn paint_scene(
        &mut self,
        ui: &mut Ui,
        water: Option<Rect>,
        palette: &Palette,
        paused: bool,
        reduced_motion: bool,
    ) {
        let viewport_visible = ui.input(|input| {
            let vp = input.viewport();
            vp.minimized != Some(true) && vp.occluded != Some(true)
        });
        let Some(water_rect) = water.filter(|rect| viewport_visible && rect.width() >= 1.0 && rect.height() >= 1.0)
        else {
            self.simulation.suspend();
            self.next_frame_at = None;
            return;
        };

        let animating = !paused && !reduced_motion;
        let now = ui.input(|input| input.time);
        let ppp = ui.pixels_per_point();
        let key = CacheKey {
            water: water_rect,
            theme: ui.ctx().theme(),
            ppp_bits: ppp.to_bits(),
        };
        let key_changed = self.cache_key != Some(key);

        let glow_id = self
            .glow_texture
            .get_or_insert_with(|| {
                ui.ctx().load_texture(
                    "manta_radial_glow",
                    paint::radial_glow_image(),
                    TextureOptions {
                        wrap_mode: TextureWrapMode::ClampToEdge,
                        ..TextureOptions::LINEAR
                    },
                )
            })
            .id();

        let due = !animating || key_changed || self.next_frame_at.is_none_or(|target| now + 0.001 >= target);
        if due {
            let started = Instant::now();
            match self
                .simulation
                .update(water_rect.width(), water_rect.height(), now, animating)
            {
                UpdateResult::Hidden => {
                    self.next_frame_at = None;
                    return;
                }
                UpdateResult::Visible { changed } => {
                    if changed || key_changed {
                        self.buffers
                            .rebuild(&self.simulation, water_rect, palette, glow_id, ppp);
                        self.cache_key = Some(key);
                    }
                }
            }
            if animating {
                let elapsed = started.elapsed().as_secs_f64();
                self.smoothed_cost += (elapsed - self.smoothed_cost) * 0.1;
                self.frame_interval = (self.smoothed_cost / FRAME_BUDGET).clamp(FASTEST_INTERVAL, SLOWEST_INTERVAL);
                let next = match self.next_frame_at {
                    Some(prev) if prev + self.frame_interval > now + 0.001 => prev + self.frame_interval,
                    _ => now + self.frame_interval,
                };
                self.next_frame_at = Some(next);
            } else {
                self.next_frame_at = None;
            }
        }

        self.buffers.paint(ui, water_rect, palette);

        if animating {
            let delay = self.next_frame_at.map_or(self.frame_interval, |target| {
                (target - now).clamp(0.004, SLOWEST_INTERVAL)
            });
            ui.ctx().request_repaint_after(Duration::from_secs_f64(delay));
        }
    }

    /// Shows the circular playback toggle when the water is visible and motion is not system-reduced.
    /// Returns `Some(new_paused)` on an explicit toggle.
    pub fn show_control(
        ui: &mut Ui,
        water: Option<Rect>,
        palette: &Palette,
        language: Language,
        paused: bool,
        reduced_motion: bool,
    ) -> Option<bool> {
        if reduced_motion {
            return None;
        }
        let water_rect = water.filter(|rect| rect.width() >= 1.0 && rect.height() >= 1.0)?;
        if control::show(ui, water_rect, palette, language, paused) {
            ui.ctx().request_repaint();
            Some(!paused)
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn sim_time(&self) -> f64 {
        self.simulation.sim_time()
    }

    #[cfg(test)]
    pub fn ambient_time(&self) -> f64 {
        self.simulation.ambient_time()
    }

    #[cfg(test)]
    pub fn meshes(&self) -> (&eframe::egui::Mesh, &eframe::egui::Mesh) {
        self.buffers.meshes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_i18n::Text;
    use eframe::egui::{Event, Key, Modifiers, PointerButton, pos2, vec2};

    const WATER: Rect = Rect::from_min_max(pos2(542.0, 32.0), pos2(1176.0, 736.0));
    const WINDOW_SIZE: eframe::egui::Vec2 = vec2(1200.0, 760.0);

    #[test]
    fn paused_and_reduced_motion_render_valid_geometry_without_timed_repaints() {
        for (paused, reduced) in [(true, false), (false, true), (true, true)] {
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut panel = MantaPanel::with_seed(5);
            // egui runs two immediate settle passes after context creation and texture upload.
            for t in [0.0, 0.5] {
                window.run_at(t, Vec::new(), |ui| {
                    let palette = Palette::of(ui.ctx());
                    panel.paint_scene(ui, Some(WATER), palette, paused, reduced);
                });
                assert!((panel.sim_time() - 2.0).abs() < 1e-6);
            }
            let output = window.run_at(1.0, Vec::new(), |ui| {
                let palette = Palette::of(ui.ctx());
                panel.paint_scene(ui, Some(WATER), palette, paused, reduced);
            });
            assert_eq!(
                output.repaint_delay,
                Duration::MAX,
                "paused={paused}, reduced={reduced}"
            );
            assert!((panel.sim_time() - 2.0).abs() < 1e-6);
            let (glow, fg) = panel.meshes();
            assert!(glow.is_valid() && !glow.is_empty());
            assert!(fg.is_valid() && !fg.is_empty());
            for vertex in glow.vertices.iter().chain(&fg.vertices) {
                assert!(vertex.pos.x.is_finite() && vertex.pos.y.is_finite());
            }
        }
    }

    #[test]
    fn moving_requests_bounded_repaints_and_suspends_when_minimized_occluded_or_hidden() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut panel = MantaPanel::with_seed(9);

        let active = window.run_at(0.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, false);
        });
        assert!(active.repaint_delay < Duration::from_millis(50));

        let step = window.run_at(0.02, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, false);
        });
        assert!(step.repaint_delay < Duration::from_millis(50));
        assert!(panel.sim_time() > 0.0);
        let frozen_sim = panel.sim_time();
        let frozen_ambient = panel.ambient_time();

        // Minimized suspends simulation and timed repaints.
        window.set_minimized(true);
        let min_out = window.run_at(5.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, false);
        });
        assert_eq!(min_out.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), frozen_sim);
        window.set_minimized(false);

        // Occluded suspends simulation and timed repaints.
        window.set_occluded(true);
        let occ_out = window.run_at(10.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, false);
        });
        assert_eq!(occ_out.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), frozen_sim);
        window.set_occluded(false);

        // Restoring after 10 seconds resumes smoothly with no catch-up jump.
        let restore = window.run_at(10.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, false);
        });
        assert!(restore.repaint_delay < Duration::from_millis(50));
        assert_eq!(panel.sim_time(), frozen_sim);
        assert_eq!(panel.ambient_time(), frozen_ambient);

        // Compact collapse (`water = None`) stops timed repaints too.
        let collapsed = window.run_at(10.02, Vec::new(), |ui| {
            panel.paint_scene(ui, None, Palette::of(ui.ctx()), false, false);
        });
        assert_eq!(collapsed.repaint_delay, Duration::MAX);
    }

    #[test]
    fn paused_scene_redraws_cleanly_after_theme_and_size_changes() {
        let window = Window::new(WINDOW_SIZE, 1.5, 1.0);
        let mut panel = MantaPanel::with_seed(13);
        window.run_at(0.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), true, false);
        });
        let dark_color = panel.meshes().1.vertices.last().unwrap().color;

        window.set_theme(Theme::Light);
        let resized = Rect::from_min_max(pos2(400.0, 32.0), pos2(900.0, 560.0));
        // Theme change schedules two egui settle passes; the following pass stays idle.
        for t in [1.0, 1.5] {
            window.run_at(t, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(resized), Palette::of(ui.ctx()), true, false);
            });
        }
        let out = window.run_at(2.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(resized), Palette::of(ui.ctx()), true, false);
        });
        assert_eq!(out.repaint_delay, Duration::MAX);
        let (_, fg) = panel.meshes();
        assert!(fg.is_valid() && !fg.is_empty());
        // Light theme contour color differs from dark theme even while paused.
        let light_color = fg.vertices.iter().find(|v| v.color.a() > 0).unwrap().color;
        assert_ne!(light_color, dark_color);
    }

    #[test]
    fn playback_control_localizes_activates_with_mouse_and_keyboard_and_hides_on_reduced_motion() {
        for language in Language::ALL {
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut paused = false;

            let out = window.run_at(0.0, Vec::new(), |ui| {
                MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, false);
            });
            let pause_widget = find(&out.widgets, language.text(Text::PauseAnimation));
            assert!(WATER.contains_rect(pause_widget.rect));
            assert_eq!(pause_widget.rect, control::button_rect(WATER));

            // Tab focuses the control; Space toggles pause; Enter toggles back to playing.
            window.run_at(0.1, press(Key::Tab), |ui| {
                MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, false);
            });
            window.run_at(0.2, press(Key::Space), |ui| {
                if let Some(next) =
                    MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, false)
                {
                    paused = next;
                }
            });
            assert!(paused, "{language:?}");

            let paused_out = window.run_at(0.3, Vec::new(), |ui| {
                MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, false);
            });
            find(&paused_out.widgets, language.text(Text::PlayAnimation));

            window.run_at(0.4, press(Key::Enter), |ui| {
                if let Some(next) =
                    MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, false)
                {
                    paused = next;
                }
            });
            assert!(!paused, "{language:?}");

            // Mouse click toggles as well.
            let center = control::button_rect(WATER).center();
            for pressed_flag in [None, Some(true), Some(false)] {
                let mut events = vec![Event::PointerMoved(center)];
                if let Some(flag) = pressed_flag {
                    events.push(Event::PointerButton {
                        pos: center,
                        button: PointerButton::Primary,
                        pressed: flag,
                        modifiers: Modifiers::NONE,
                    });
                }
                window.run_at(0.5, events, |ui| {
                    if let Some(next) =
                        MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, false)
                    {
                        paused = next;
                    }
                });
            }
            assert!(paused, "mouse click should toggle for {language:?}");

            // Under reduced motion the control is completely absent and cannot receive focus or clicks.
            let reduced_out = window.run_at(0.6, press(Key::Tab), |ui| {
                assert_eq!(
                    MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, true),
                    None
                );
            });
            assert!(reduced_out.widgets.is_empty(), "{language:?}");
        }
    }
}
