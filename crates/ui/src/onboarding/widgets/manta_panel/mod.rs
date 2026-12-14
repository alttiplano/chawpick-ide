mod assets;
mod control;
mod math;
mod paint;
mod simulation;
mod svg_path;
mod swimmer;

use std::time::{Duration, Instant};

use app_i18n::Language;
use eframe::egui::{Rect, TextureHandle, TextureOptions, TextureWrapMode, Theme, Ui};

use crate::theme::{MotionPreference, Palette};

use paint::PaintBuffers;
use simulation::{FIXED_STEP, MotionMode, Simulation, UpdateResult};

// ----------------------------- MARK: Constants

// Adaptive frame-rate budget bounded between 60 Hz and 15 Hz.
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

    #[cfg(test)]
    pub fn without_logo(seed: u64) -> Self {
        Self::from_simulation(Simulation::without_logo(seed))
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
    /// Suspends simulation and timed repaints whenever paused, reduced, pending, hidden, minimized or collapsed.
    pub fn paint_scene(
        &mut self,
        ui: &mut Ui,
        water: Option<Rect>,
        palette: &Palette,
        paused: bool,
        motion: MotionPreference,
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

        let mode = if paused {
            MotionMode::Paused
        } else if motion == MotionPreference::Normal {
            MotionMode::Playing
        } else {
            MotionMode::ReducedMotion
        };
        let animating = mode == MotionMode::Playing;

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
                .update(water_rect.width(), water_rect.height(), now, mode)
            {
                UpdateResult::Hidden => {
                    self.next_frame_at = None;
                    return;
                }
                UpdateResult::Visible { changed } => {
                    if changed || key_changed {
                        self.buffers
                            .rebuild(&self.simulation, water_rect, key.theme, palette, glow_id, ppp);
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

    /// Shows the circular playback toggle when the water is visible and normal motion is confirmed.
    /// Returns `Some(new_paused)` on an explicit toggle.
    pub fn show_control(
        ui: &mut Ui,
        water: Option<Rect>,
        palette: &Palette,
        language: Language,
        paused: bool,
        motion: MotionPreference,
    ) -> Option<bool> {
        if motion != MotionPreference::Normal {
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
    pub fn swimmer_pos(&self) -> Option<(f64, f64)> {
        self.simulation.swimmer_pos()
    }

    #[cfg(test)]
    pub fn swimmer_span(&self) -> Option<f64> {
        self.simulation.swimmer_span()
    }

    #[cfg(test)]
    pub fn swimmer_presence(&self) -> f64 {
        self.simulation.swimmer_presence()
    }

    #[cfg(test)]
    pub fn label_box(&self) -> [f32; 4] {
        self.simulation.label_box()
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
    use eframe::egui::{Color32, Event, Key, Modifiers, PointerButton, pos2, vec2};

    const WATER: Rect = Rect::from_min_max(pos2(542.0, 32.0), pos2(1176.0, 736.0));
    const WINDOW_SIZE: eframe::egui::Vec2 = vec2(1200.0, 760.0);

    fn assert_rgb_close(actual: Color32, expected: Color32, context: &str) {
        let [ar, ag, ab, _] = actual.to_srgba_unmultiplied();
        let [er, eg, eb, _] = expected.to_srgba_unmultiplied();
        assert!(
            ar.abs_diff(er) <= 2 && ag.abs_diff(eg) <= 2 && ab.abs_diff(eb) <= 2,
            "{context}: expected RGB ({er}, {eg}, {eb}), got ({ar}, {ag}, {ab})"
        );
    }

    fn assert_valid_meshes(panel: &MantaPanel) {
        let (glow, fg) = panel.meshes();
        assert!(glow.is_valid() && !glow.is_empty());
        assert!(fg.is_valid() && !fg.is_empty());
        for vertex in glow.vertices.iter().chain(&fg.vertices) {
            assert!(vertex.pos.x.is_finite() && vertex.pos.y.is_finite());
        }
    }

    #[test]
    fn paused_pending_and_reduced_motion_render_settled_geometry_without_timed_repaints() {
        let cases = [
            (true, MotionPreference::Normal),
            (false, MotionPreference::Reduced),
            (true, MotionPreference::Reduced),
            (false, MotionPreference::Pending),
            (true, MotionPreference::Pending),
        ];
        for (paused, motion) in cases {
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut panel = MantaPanel::with_seed(5);
            // egui runs two immediate settle passes after context creation and texture upload.
            for t in [0.0, 0.5] {
                window.run_at(t, Vec::new(), |ui| {
                    let palette = Palette::of(ui.ctx());
                    panel.paint_scene(ui, Some(WATER), palette, paused, motion);
                });
                assert!((panel.sim_time() - 2.0).abs() < 1e-6);
                assert_eq!(panel.swimmer_presence(), 1.0);
            }
            let output = window.run_at(1.0, Vec::new(), |ui| {
                let palette = Palette::of(ui.ctx());
                panel.paint_scene(ui, Some(WATER), palette, paused, motion);
            });
            assert_eq!(
                output.repaint_delay,
                Duration::MAX,
                "paused={paused}, motion={motion:?}"
            );
            assert!((panel.sim_time() - 2.0).abs() < 1e-6);
            assert_eq!(panel.ambient_time(), 0.0);
            assert_eq!(panel.swimmer_presence(), 1.0);
            assert_valid_meshes(&panel);
        }
    }

    #[test]
    fn pending_motion_holds_visible_static_pose_until_system_preference_resolves() {
        // Branch A: slow portal resolves to Reduced after 650 ms.
        {
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut panel = MantaPanel::with_seed(6);
            for t in [0.0, 0.25, 0.5] {
                window.run_at(t, Vec::new(), |ui| {
                    let palette = Palette::of(ui.ctx());
                    panel.paint_scene(ui, Some(WATER), palette, false, MotionPreference::Pending);
                    assert_eq!(
                        MantaPanel::show_control(
                            ui,
                            Some(WATER),
                            palette,
                            Language::English,
                            false,
                            MotionPreference::Pending
                        ),
                        None
                    );
                });
            }
            let pose = panel.swimmer_pos();
            assert_eq!(panel.swimmer_presence(), 1.0);
            let resolved = window.run_at(0.65, Vec::new(), |ui| {
                let palette = Palette::of(ui.ctx());
                panel.paint_scene(ui, Some(WATER), palette, false, MotionPreference::Reduced);
            });
            assert_eq!(resolved.repaint_delay, Duration::MAX);
            assert_eq!(panel.swimmer_pos(), pose);
            assert_eq!(panel.swimmer_presence(), 1.0);
            assert_eq!(panel.ambient_time(), 0.0);
        }

        // Branch B: slow portal resolves to Normal after 650 ms and resumes smoothly without catch-up.
        {
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut panel = MantaPanel::with_seed(6);
            for t in [0.0, 0.3] {
                window.run_at(t, Vec::new(), |ui| {
                    panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Pending);
                });
            }
            let sim_before = panel.sim_time();
            let first_normal = window.run_at(0.65, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
            });
            assert!(first_normal.repaint_delay < Duration::from_millis(50));
            assert_eq!(panel.sim_time(), sim_before);
            assert_eq!(panel.ambient_time(), 0.0);

            window.run_at(0.65 + FIXED_STEP, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
            });
            assert!((panel.sim_time() - (sim_before + FIXED_STEP)).abs() < 1e-6);
            assert!((panel.ambient_time() - FIXED_STEP).abs() < 1e-6);
        }
    }

    #[test]
    fn reduced_motion_arriving_during_fade_in_completes_visible_pose_and_stops() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut panel = MantaPanel::with_seed(7);

        for step in 0..16 {
            let t = step as f64 * FIXED_STEP;
            window.run_at(t, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
            });
        }
        assert!(panel.swimmer_presence() > 0.0 && panel.swimmer_presence() < 0.5);
        let ambient_before = panel.ambient_time();
        assert!(ambient_before > 0.0);

        window.run_at(0.3, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Reduced);
        });
        assert_eq!(panel.swimmer_presence(), 1.0);
        assert_eq!(panel.ambient_time(), ambient_before);

        let settled = window.run_at(1.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Reduced);
        });
        assert_eq!(settled.repaint_delay, Duration::MAX);
        assert_eq!(panel.swimmer_presence(), 1.0);
        assert_eq!(panel.ambient_time(), ambient_before);
        // Settled manta lifts contour vertices well above resting alpha.
        let max_alpha = panel.meshes().1.vertices.iter().map(|v| v.color.a()).max().unwrap_or(0);
        assert!(
            max_alpha >= 150,
            "expected visible lifted manta, got max alpha {max_alpha}"
        );
    }

    #[test]
    fn reduced_motion_after_fade_in_preserves_pose_and_turning_off_resumes_smoothly() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut panel = MantaPanel::with_seed(8);

        for step in 0..150 {
            let t = step as f64 * FIXED_STEP;
            window.run_at(t, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
            });
        }
        assert_eq!(panel.swimmer_presence(), 1.0);
        let settled_time = panel.sim_time();
        let settled_ambient = panel.ambient_time();
        let settled_pos = panel.swimmer_pos();

        window.run_at(3.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Reduced);
        });
        let idle = window.run_at(13.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Reduced);
        });
        assert_eq!(idle.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), settled_time);
        assert_eq!(panel.ambient_time(), settled_ambient);
        assert_eq!(panel.swimmer_pos(), settled_pos);

        // Turning reduced motion off after 10 s resumes without a catch-up jump.
        let resumed = window.run_at(13.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert!(resumed.repaint_delay < Duration::from_millis(50));
        assert_eq!(panel.sim_time(), settled_time);
        assert_eq!(panel.ambient_time(), settled_ambient);

        window.run_at(13.0 + FIXED_STEP, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert!((panel.sim_time() - (settled_time + FIXED_STEP)).abs() < 1e-6);
        assert!((panel.ambient_time() - (settled_ambient + FIXED_STEP)).abs() < 1e-6);
    }

    #[test]
    fn explicit_pause_freezes_exact_pose_and_stays_paused_across_reduced_motion_toggles() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut panel = MantaPanel::with_seed(11);

        for step in 0..20 {
            let t = step as f64 * FIXED_STEP;
            window.run_at(t, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
            });
        }
        let frozen_presence = panel.swimmer_presence();
        let frozen_sim = panel.sim_time();
        let frozen_ambient = panel.ambient_time();
        let frozen_pos = panel.swimmer_pos();
        assert!(frozen_presence > 0.0 && frozen_presence < 0.6);

        // Explicit user pause freezes exact pose, including mid-fade presence.
        window.run_at(0.5, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), true, MotionPreference::Normal);
        });
        assert_eq!(panel.swimmer_presence(), frozen_presence);
        assert_eq!(panel.sim_time(), frozen_sim);
        assert_eq!(panel.ambient_time(), frozen_ambient);
        assert_eq!(panel.swimmer_pos(), frozen_pos);

        // System switches reduced motion on, then off again; user pause remains intact.
        window.run_at(2.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), true, MotionPreference::Reduced);
        });
        let back_normal = window.run_at(5.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), true, MotionPreference::Normal);
        });
        assert_eq!(back_normal.repaint_delay, Duration::MAX);
        assert_eq!(panel.swimmer_presence(), frozen_presence);
        assert_eq!(panel.sim_time(), frozen_sim);
        assert_eq!(panel.ambient_time(), frozen_ambient);
        assert_eq!(panel.swimmer_pos(), frozen_pos);
    }

    #[test]
    fn moving_requests_bounded_repaints_and_suspends_when_minimized_occluded_or_hidden() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut panel = MantaPanel::with_seed(9);

        let active = window.run_at(0.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert!(active.repaint_delay < Duration::from_millis(50));

        let step = window.run_at(0.02, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert!(step.repaint_delay < Duration::from_millis(50));
        assert!(panel.sim_time() > 0.0);
        let frozen_sim = panel.sim_time();
        let frozen_ambient = panel.ambient_time();

        window.set_minimized(true);
        let min_out = window.run_at(5.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert_eq!(min_out.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), frozen_sim);
        window.set_minimized(false);

        window.set_occluded(true);
        let occ_out = window.run_at(10.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert_eq!(occ_out.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), frozen_sim);
        window.set_occluded(false);

        let restore = window.run_at(10.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert!(restore.repaint_delay < Duration::from_millis(50));
        assert_eq!(panel.sim_time(), frozen_sim);
        assert_eq!(panel.ambient_time(), frozen_ambient);

        let collapsed = window.run_at(10.02, Vec::new(), |ui| {
            panel.paint_scene(ui, None, Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert_eq!(collapsed.repaint_delay, Duration::MAX);
    }

    #[test]
    fn paused_scene_updates_visible_theme_colors_independently_of_resize() {
        let window = Window::new(WINDOW_SIZE, 1.5, 1.0);
        let mut panel = MantaPanel::with_seed(13);

        let mut dark_palette = None;
        for t in [0.0, 0.25] {
            window.run_at(t, Vec::new(), |ui| {
                let palette = Palette::of(ui.ctx());
                dark_palette = Some(palette);
                panel.paint_scene(ui, Some(WATER), palette, true, MotionPreference::Normal);
            });
        }
        let dark_palette = dark_palette.unwrap();
        let dark_sim = panel.sim_time();
        let dark_ambient = panel.ambient_time();

        let (dark_glow, dark_fg) = panel.meshes();
        let dark_glow_count = dark_glow.vertices.len();
        let dark_fg_count = dark_fg.vertices.len();
        let dark_glow_color = dark_glow.vertices[0].color;
        assert_eq!(dark_glow_color, dark_palette.water_glow);

        // Pick a high-alpha lifted manta contour vertex (specks only reach alpha 38).
        let (peak_idx, dark_peak_pos, dark_peak_color) = dark_fg
            .vertices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.color.a() >= 150)
            .max_by_key(|(_, v)| v.color.a())
            .map(|(i, v)| (i, v.pos, v.color))
            .expect("settled manta should produce lifted visible contour vertices");
        assert_rgb_close(dark_peak_color, dark_palette.contour, "dark lifted contour");

        // Switch ONLY theme at the exact same water rectangle while paused.
        window.set_theme(Theme::Light);
        let mut light_palette = None;
        for t in [1.0, 1.5] {
            window.run_at(t, Vec::new(), |ui| {
                let palette = Palette::of(ui.ctx());
                light_palette = Some(palette);
                panel.paint_scene(ui, Some(WATER), palette, true, MotionPreference::Normal);
            });
        }
        let out = window.run_at(2.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), true, MotionPreference::Normal);
        });
        let light_palette = light_palette.unwrap();

        assert_eq!(out.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), dark_sim);
        assert_eq!(panel.ambient_time(), dark_ambient);
        assert_valid_meshes(&panel);

        let (light_glow, light_fg) = panel.meshes();
        assert_eq!(light_glow.vertices.len(), dark_glow_count);
        assert_eq!(light_fg.vertices.len(), dark_fg_count);

        assert_eq!(light_glow.vertices[0].color, light_palette.water_glow);
        assert_ne!(light_glow.vertices[0].color, dark_glow_color);

        let light_peak = light_fg.vertices[peak_idx];
        assert_eq!(light_peak.pos, dark_peak_pos);
        assert!(light_peak.color.a() >= 140);
        assert_ne!(light_peak.color, dark_peak_color);
        assert_rgb_close(light_peak.color, light_palette.contour, "light lifted contour");
    }

    #[test]
    fn paused_scene_redraws_cleanly_after_resize() {
        let window = Window::new(WINDOW_SIZE, 1.5, 1.0);
        let mut panel = MantaPanel::with_seed(13);
        for t in [0.0, 0.25] {
            window.run_at(t, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), true, MotionPreference::Normal);
            });
        }
        let paused_sim = panel.sim_time();
        let paused_ambient = panel.ambient_time();
        let initial_span = panel.swimmer_span().unwrap();

        let narrow = Rect::from_min_max(pos2(300.0, 32.0), pos2(480.0, 360.0));
        window.run_at(1.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(narrow), Palette::of(ui.ctx()), true, MotionPreference::Normal);
        });
        let out = window.run_at(1.5, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(narrow), Palette::of(ui.ctx()), true, MotionPreference::Normal);
        });
        assert_eq!(out.repaint_delay, Duration::MAX);
        assert_eq!(panel.sim_time(), paused_sim);
        assert_eq!(panel.ambient_time(), paused_ambient);
        assert_valid_meshes(&panel);
        assert!(panel.swimmer_span().unwrap() < initial_span);
        assert!(panel.swimmer_span().unwrap() <= narrow.width() as f64 * 0.65 + 1e-6);
    }

    #[test]
    fn missing_logo_fallback_paints_ambient_water_without_panicking() {
        let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
        let mut panel = MantaPanel::without_logo(21);

        let playing = window.run_at(0.0, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Normal);
        });
        assert!(playing.repaint_delay < Duration::from_millis(50));
        assert_valid_meshes(&panel);
        assert_eq!(panel.swimmer_pos(), None);

        for t in [0.5, 1.0] {
            window.run_at(t, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Reduced);
            });
        }
        let reduced = window.run_at(1.5, Vec::new(), |ui| {
            panel.paint_scene(ui, Some(WATER), Palette::of(ui.ctx()), false, MotionPreference::Reduced);
        });
        assert_eq!(reduced.repaint_delay, Duration::MAX);
        assert_valid_meshes(&panel);
    }

    #[test]
    fn narrow_water_panels_scale_manta_and_version_label_cleanly() {
        let cases = [
            (WATER, 220.0, 420.0),
            (Rect::from_min_max(pos2(400.0, 32.0), pos2(876.0, 576.0)), 220.0, 420.0),
            (Rect::from_min_max(pos2(300.0, 32.0), pos2(460.0, 376.0)), 72.0, 105.0),
            (Rect::from_min_max(pos2(240.0, 32.0), pos2(400.0, 260.0)), 72.0, 105.0),
        ];
        for (rect, min_span, max_span) in cases {
            let window = Window::new(WINDOW_SIZE, 1.25, 1.0);
            let mut panel = MantaPanel::with_seed(17);
            window.run_at(0.0, Vec::new(), |ui| {
                panel.paint_scene(ui, Some(rect), Palette::of(ui.ctx()), true, MotionPreference::Normal);
            });
            let span = panel.swimmer_span().unwrap();
            assert!(
                span >= min_span - 1e-6 && span <= max_span + 1e-6,
                "rect={rect:?}: span={span}, expected {min_span}..={max_span}"
            );
            let lb = panel.label_box();
            assert!(lb[0] >= 0.0 && lb[2] <= rect.width() + 1e-4, "rect={rect:?}: lb={lb:?}");
            assert!(
                lb[1] >= 0.0 && lb[3] <= rect.height() + 1e-4,
                "rect={rect:?}: lb={lb:?}"
            );
            assert_valid_meshes(&panel);
        }
    }

    #[test]
    fn playback_control_localizes_activates_with_mouse_and_keyboard_and_hides_when_not_normal() {
        for language in Language::ALL {
            let window = Window::new(WINDOW_SIZE, 1.0, 1.0);
            let mut paused = false;

            let out = window.run_at(0.0, Vec::new(), |ui| {
                MantaPanel::show_control(
                    ui,
                    Some(WATER),
                    Palette::of(ui.ctx()),
                    language,
                    paused,
                    MotionPreference::Normal,
                );
            });
            let pause_widget = find(&out.widgets, language.text(Text::PauseAnimation));
            assert!(WATER.contains_rect(pause_widget.rect));
            assert_eq!(pause_widget.rect, control::button_rect(WATER));

            // Tab focuses the control; Space toggles pause; Enter toggles back to playing.
            window.run_at(0.1, press(Key::Tab), |ui| {
                MantaPanel::show_control(
                    ui,
                    Some(WATER),
                    Palette::of(ui.ctx()),
                    language,
                    paused,
                    MotionPreference::Normal,
                );
            });
            window.run_at(0.2, press(Key::Space), |ui| {
                if let Some(next) = MantaPanel::show_control(
                    ui,
                    Some(WATER),
                    Palette::of(ui.ctx()),
                    language,
                    paused,
                    MotionPreference::Normal,
                ) {
                    paused = next;
                }
            });
            assert!(paused, "{language:?}");

            let paused_out = window.run_at(0.3, Vec::new(), |ui| {
                MantaPanel::show_control(
                    ui,
                    Some(WATER),
                    Palette::of(ui.ctx()),
                    language,
                    paused,
                    MotionPreference::Normal,
                );
            });
            find(&paused_out.widgets, language.text(Text::PlayAnimation));

            window.run_at(0.4, press(Key::Enter), |ui| {
                if let Some(next) = MantaPanel::show_control(
                    ui,
                    Some(WATER),
                    Palette::of(ui.ctx()),
                    language,
                    paused,
                    MotionPreference::Normal,
                ) {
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
                    if let Some(next) = MantaPanel::show_control(
                        ui,
                        Some(WATER),
                        Palette::of(ui.ctx()),
                        language,
                        paused,
                        MotionPreference::Normal,
                    ) {
                        paused = next;
                    }
                });
            }
            assert!(paused, "mouse click should toggle for {language:?}");

            // Under reduced or pending motion the control is absent and cannot receive focus.
            for motion in [MotionPreference::Reduced, MotionPreference::Pending] {
                let hidden_out = window.run_at(0.6, press(Key::Tab), |ui| {
                    assert_eq!(
                        MantaPanel::show_control(ui, Some(WATER), Palette::of(ui.ctx()), language, paused, motion),
                        None
                    );
                });
                assert!(hidden_out.widgets.is_empty(), "{language:?}, {motion:?}");
            }
        }
    }
}
