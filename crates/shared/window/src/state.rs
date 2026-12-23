use eframe::egui::{Context, Vec2, ViewportCommand, vec2};

pub const INITIAL_SIZE: Vec2 = vec2(1200.0, 760.0);
pub const MIN_SIZE: Vec2 = vec2(640.0, 400.0);
// Preserve the storage key used by existing installations.
const MAIN_LAYOUT_KEY: &str = "editor_before_onboarding";
const RESTORE_GRACE_SECONDS: f64 = 0.5;

#[derive(Default)]
pub struct WindowState {
    // eframe persists the visible window. Keep the main layout while a temporary view is active.
    saved_main: Option<(Vec2, bool)>,
    normal_size: Option<Vec2>,
    temporary_active: bool,
    awaiting_unmaximize: bool,
    retry_minimum_until: f64,
}

impl WindowState {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let saved_main = storage
            .and_then(|storage| eframe::get_value::<(Vec2, bool)>(storage, MAIN_LAYOUT_KEY))
            .filter(|(size, _)| size.is_finite() && size.x >= MIN_SIZE.x && size.y >= MIN_SIZE.y);
        Self {
            saved_main,
            ..Self::default()
        }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Some(main) = self.saved_main {
            eframe::set_value(storage, MAIN_LAYOUT_KEY, &main);
        } else if storage.get_string(MAIN_LAYOUT_KEY).is_some() {
            storage.remove_string(MAIN_LAYOUT_KEY);
        }
    }

    /// Temporarily disable maximization and fit the initial size to the monitor.
    pub fn apply_temporary_layout(&mut self, ctx: &Context) {
        let (size, maximized, minimized, monitor, now) = ctx.input(|i| {
            let v = i.viewport();
            (
                i.viewport_rect().size(),
                v.maximized == Some(true),
                v.minimized == Some(true),
                v.monitor_size,
                i.time,
            )
        });
        if minimized {
            return;
        }
        let entering = !self.temporary_active;
        if entering {
            let normal = if maximized {
                self.normal_size.unwrap_or(INITIAL_SIZE)
            } else {
                size.max(MIN_SIZE)
            };
            self.saved_main.get_or_insert((normal, maximized));
            self.temporary_active = true;
            buttons(ctx, false);
        }

        // Some compositors ignore size requests until the unmaximize has taken effect.
        if maximized {
            if !self.awaiting_unmaximize {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                ctx.request_repaint();
                self.awaiting_unmaximize = true;
            }
            return;
        }

        // A first Wayland configure or a late unmaximize can restore the minimum
        // after our size request. Retry it once, before any manual resize.
        if entering || self.awaiting_unmaximize {
            self.retry_minimum_until = now + RESTORE_GRACE_SECONDS;
            self.awaiting_unmaximize = false;
        } else {
            if now >= self.retry_minimum_until {
                return;
            }
            if ctx.input(|i| i.pointer.any_pressed()) {
                self.retry_minimum_until = 0.0;
                return;
            }
            if (size - MIN_SIZE).length() > 1.0 {
                return;
            }
            self.retry_minimum_until = 0.0;
        }

        let target = temporary_size(monitor);
        if (target - size).length() > 1.0 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(target));
            ctx.request_repaint();
        }
    }

    /// Restore the main layout on return and track subsequent manual resizes.
    pub fn apply_main_layout(&mut self, ctx: &Context) {
        if let Some((size, maximized)) = self.saved_main.take() {
            self.temporary_active = false;
            self.awaiting_unmaximize = false;
            self.retry_minimum_until = 0.0;
            self.normal_size = Some(size);
            buttons(ctx, true);
            let monitor = ctx.input(|i| valid_monitor(i.viewport().monitor_size));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(
                monitor.map_or(size, |m| size.min(m).max(MIN_SIZE)),
            ));
            if maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            return;
        }
        ctx.input(|i| {
            let v = i.viewport();
            if v.maximized != Some(true) && v.minimized != Some(true) && v.fullscreen != Some(true) {
                self.normal_size = Some(i.viewport_rect().size().max(MIN_SIZE));
            }
        });
    }
}

fn valid_monitor(monitor: Option<Vec2>) -> Option<Vec2> {
    // Wayland can report zero dimensions while the output mode is unknown.
    monitor.filter(|size| size.is_finite() && size.min_elem() > 0.0)
}

fn temporary_size(monitor: Option<Vec2>) -> Vec2 {
    // Monitor bounds include system panels. Leave a small margin on compact displays.
    valid_monitor(monitor).map_or(INITIAL_SIZE, |m| INITIAL_SIZE.min(m * 0.95).max(MIN_SIZE))
}

fn buttons(ctx: &Context, maximize: bool) {
    ctx.send_viewport_cmd(ViewportCommand::EnableButtons {
        close: true,
        minimized: true,
        maximize,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use ViewportCommand::{EnableButtons, InnerSize, Maximized};
    use eframe::Storage;

    #[derive(Default)]
    struct Memory(Option<String>);

    impl Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            assert_eq!(key, MAIN_LAYOUT_KEY);
            self.0.clone()
        }

        fn set_string(&mut self, key: &str, value: String) {
            assert_eq!(key, MAIN_LAYOUT_KEY);
            self.0 = Some(value);
        }

        fn remove_string(&mut self, key: &str) {
            assert_eq!(key, MAIN_LAYOUT_KEY);
            self.0 = None;
        }

        fn flush(&mut self) {}
    }

    fn draw(window: &Window, state: &mut WindowState, main: bool) -> Vec<ViewportCommand> {
        window
            .run(Vec::new(), |ui| {
                if main {
                    state.apply_main_layout(ui.ctx());
                } else {
                    state.apply_temporary_layout(ui.ctx());
                }
            })
            .commands
    }

    #[test]
    fn restores_the_layout_saved_before_the_window_crate_was_extracted() {
        let mut storage = Memory::default();
        let size = vec2(980., 680.);
        eframe::set_value(&mut storage, "editor_before_onboarding", &(size, true));

        let mut state = WindowState::load(Some(&storage));
        let window = Window::new(INITIAL_SIZE, 1., 1.);
        let commands = draw(&window, &mut state, true);
        assert!(commands.contains(&InnerSize(size)));
        assert!(commands.contains(&Maximized(true)));
        assert!(draw(&window, &mut state, true).is_empty());
        state.save(&mut storage);
        assert!(storage.0.is_none());
    }

    #[test]
    fn temporary_layout_fits_compact_displays_without_shrinking_below_the_minimum() {
        assert_eq!(temporary_size(None), INITIAL_SIZE);
        assert_eq!(temporary_size(Some(Vec2::ZERO)), INITIAL_SIZE);
        assert_eq!(temporary_size(Some(vec2(1920., 0.))), INITIAL_SIZE);
        assert_eq!(temporary_size(Some(vec2(1920., 1080.))), INITIAL_SIZE);
        assert_eq!(temporary_size(Some(vec2(1000., 700.))), vec2(950., 665.));
        assert_eq!(temporary_size(Some(MIN_SIZE)), MIN_SIZE);
    }

    #[test]
    fn late_minimum_after_unmaximize_is_corrected_once() {
        let mut window = Window::new(vec2(1920., 1048.), 1., 1.);
        let mut state = WindowState::default();
        window.set_maximized(true);
        draw(&window, &mut state, true);
        draw(&window, &mut state, false);
        window.set_maximized(false);
        window.resize(INITIAL_SIZE, 1., 1.);
        assert!(draw(&window, &mut state, false).is_empty());

        window.resize(MIN_SIZE, 1., 1.);
        assert_eq!(draw(&window, &mut state, false), [InnerSize(INITIAL_SIZE)]);
        assert!(draw(&window, &mut state, false).is_empty());
        assert!(draw(&window, &mut state, true).contains(&Maximized(true)));
    }

    #[test]
    fn starting_a_manual_resize_cancels_the_retry() {
        use eframe::egui::{Event, Modifiers, PointerButton};

        let mut window = Window::new(INITIAL_SIZE, 1., 1.);
        let mut state = WindowState::default();
        draw(&window, &mut state, false);
        let press = Event::PointerButton {
            pos: window.screen().right_bottom(),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        window.run(vec![press], |ui| state.apply_temporary_layout(ui.ctx()));
        window.resize(MIN_SIZE, 1., 1.);
        assert!(draw(&window, &mut state, false).is_empty());
    }

    #[test]
    fn manual_resize_to_minimum_after_restore_is_respected() {
        let mut window = Window::new(vec2(1920., 1048.), 1., 1.);
        let mut state = WindowState::default();
        window.set_maximized(true);
        draw(&window, &mut state, false);
        window.set_maximized(false);
        window.resize(INITIAL_SIZE, 1., 1.);
        draw(&window, &mut state, false);
        window.resize(MIN_SIZE, 1., 1.);
        let output = window.run_at(2.0, Vec::new(), |ui| state.apply_temporary_layout(ui.ctx()));
        assert!(output.commands.is_empty());
    }

    #[test]
    fn temporary_layout_waits_for_window_manager_and_preserves_main_layout_across_restarts() {
        let normal = vec2(1030.0, 660.0);
        let mut window = Window::new(normal * 1.5, 1.5, 1.0);
        let mut state = WindowState::default();
        assert!(draw(&window, &mut state, true).is_empty());
        window.set_maximized(true);
        window.resize(vec2(2400., 1500.), 1.5, 1.0);
        assert!(draw(&window, &mut state, true).is_empty());
        let commands = draw(&window, &mut state, false);
        assert!(commands.contains(&Maximized(false)));
        assert!(commands.contains(&EnableButtons {
            close: true,
            minimized: true,
            maximize: false
        }));
        assert!(!commands.iter().any(|cmd| matches!(cmd, InnerSize(_))));
        assert!(draw(&window, &mut state, false).is_empty());

        window.set_maximized(false);
        window.resize(normal * 1.5, 1.5, 1.0);
        assert_eq!(draw(&window, &mut state, false), [InnerSize(INITIAL_SIZE)]);
        window.resize(INITIAL_SIZE * 1.5, 1.5, 1.0);
        assert!(draw(&window, &mut state, false).is_empty());
        let mut storage = Memory::default();
        state.save(&mut storage);
        let mut resumed = WindowState::load(Some(&storage));
        window.resize(MIN_SIZE * 1.5, 1.5, 1.0);
        assert!(draw(&window, &mut resumed, false).contains(&InnerSize(INITIAL_SIZE)));
        assert_eq!(draw(&window, &mut resumed, false), [InnerSize(INITIAL_SIZE)]);
        window.resize(INITIAL_SIZE * 1.5, 1.5, 1.0);
        assert_eq!(
            draw(&window, &mut resumed, true),
            [
                EnableButtons {
                    close: true,
                    minimized: true,
                    maximize: true
                },
                InnerSize(normal),
                Maximized(true),
            ]
        );
        resumed.save(&mut storage);
        assert!(storage.0.is_none());
    }

    #[test]
    fn temporary_resize_and_system_maximize_do_not_change_main_size() {
        let custom = vec2(1430., 820.);
        let mut window = Window::new(custom, 1., 1.);
        let mut state = WindowState::default();
        let initial = draw(&window, &mut state, false);
        assert!(initial.contains(&InnerSize(INITIAL_SIZE)));
        window.resize(vec2(900., 600.), 1., 1.);
        assert!(draw(&window, &mut state, false).is_empty());
        window.set_maximized(true);
        assert_eq!(draw(&window, &mut state, false), [Maximized(false)]);
        window.set_maximized(false);
        assert_eq!(draw(&window, &mut state, false), [InnerSize(INITIAL_SIZE)]);
        let restore = draw(&window, &mut state, true);
        assert!(restore.contains(&InnerSize(custom)));
        assert!(!restore.contains(&Maximized(true)));
        assert!(draw(&window, &mut state, true).is_empty());
    }
}
