use eframe::egui::{Context, Vec2, ViewportCommand, vec2};

pub const INITIAL_SIZE: Vec2 = vec2(1200.0, 760.0);
pub const MIN_SIZE: Vec2 = vec2(640.0, 400.0);
const EDITOR_KEY: &str = "editor_before_onboarding";

#[derive(Default)]
pub(super) struct WindowState {
    // eframe persists the visible window. Keep the editor separately while onboarding owns it.
    saved_editor: Option<(Vec2, bool)>,
    normal_size: Option<Vec2>,
    onboarding_active: bool,
    awaiting_unmaximize: bool,
}

impl WindowState {
    pub(super) fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let saved_editor = storage
            .and_then(|storage| eframe::get_value::<(Vec2, bool)>(storage, EDITOR_KEY))
            .filter(|(size, _)| size.is_finite() && size.x >= MIN_SIZE.x && size.y >= MIN_SIZE.y);
        Self {
            saved_editor,
            ..Self::default()
        }
    }

    pub(super) fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Some(editor) = self.saved_editor {
            eframe::set_value(storage, EDITOR_KEY, &editor);
        } else if storage.get_string(EDITOR_KEY).is_some() {
            storage.remove_string(EDITOR_KEY);
        }
    }

    pub(super) fn onboarding(&mut self, ctx: &Context) {
        let (size, maximized, minimized, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (
                i.viewport_rect().size(),
                v.maximized == Some(true),
                v.minimized == Some(true),
                v.monitor_size,
            )
        });
        if minimized {
            return;
        }
        let entering = !self.onboarding_active;
        if entering {
            let normal = if maximized {
                self.normal_size.unwrap_or(INITIAL_SIZE)
            } else {
                size.max(MIN_SIZE)
            };
            self.saved_editor.get_or_insert((normal, maximized));
            self.onboarding_active = true;
            buttons(ctx, false);
        }

        // Some compositors ignore size requests until the unmaximize has taken effect.
        if maximized {
            if !self.awaiting_unmaximize {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                ctx.request_repaint();
                self.awaiting_unmaximize = true;
            }
        } else if entering || self.awaiting_unmaximize {
            self.awaiting_unmaximize = false;
            let target = onboarding_size(monitor);
            if (target - size).length() > 1.0 {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(target));
            }
        }
    }

    pub(super) fn editor(&mut self, ctx: &Context) {
        if let Some((size, maximized)) = self.saved_editor.take() {
            self.onboarding_active = false;
            self.awaiting_unmaximize = false;
            self.normal_size = Some(size);
            buttons(ctx, true);
            let monitor = ctx.input(|i| i.viewport().monitor_size);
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

fn onboarding_size(monitor: Option<Vec2>) -> Vec2 {
    // Monitor bounds include system panels. Leave a small margin on compact displays.
    monitor.map_or(INITIAL_SIZE, |m| INITIAL_SIZE.min(m * 0.95).max(MIN_SIZE))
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
            assert_eq!(key, EDITOR_KEY);
            self.0.clone()
        }

        fn set_string(&mut self, key: &str, value: String) {
            assert_eq!(key, EDITOR_KEY);
            self.0 = Some(value);
        }

        fn remove_string(&mut self, key: &str) {
            assert_eq!(key, EDITOR_KEY);
            self.0 = None;
        }

        fn flush(&mut self) {}
    }

    fn draw(window: &Window, state: &mut WindowState, editor: bool) -> Vec<ViewportCommand> {
        window
            .run(Vec::new(), |ui| {
                if editor {
                    state.editor(ui.ctx());
                } else {
                    state.onboarding(ui.ctx());
                }
            })
            .commands
    }

    #[test]
    fn onboarding_fits_compact_displays_without_shrinking_below_the_minimum() {
        assert_eq!(onboarding_size(None), INITIAL_SIZE);
        assert_eq!(onboarding_size(Some(vec2(1920., 1080.))), INITIAL_SIZE);
        assert_eq!(onboarding_size(Some(vec2(1000., 700.))), vec2(950., 665.));
        assert_eq!(onboarding_size(Some(MIN_SIZE)), MIN_SIZE);
    }

    #[test]
    fn logout_waits_for_window_manager_and_preserves_editor_across_restarts() {
        let normal = vec2(1030.0, 660.0);
        let mut window = Window::new(normal * 1.5, 1.5, 1.0);
        let mut state = WindowState::default();
        assert!(draw(&window, &mut state, true).is_empty());
        window.set_maximized(true);
        window.resize(vec2(2400., 1500.), 1.5, 1.0);
        assert!(draw(&window, &mut state, true).is_empty());
        let logout = draw(&window, &mut state, false);
        assert!(logout.contains(&Maximized(false)));
        assert!(logout.contains(&EnableButtons {
            close: true,
            minimized: true,
            maximize: false
        }));
        assert!(!logout.iter().any(|cmd| matches!(cmd, InnerSize(_))));
        assert!(draw(&window, &mut state, false).is_empty());

        window.set_maximized(false);
        window.resize(normal * 1.5, 1.5, 1.0);
        assert_eq!(draw(&window, &mut state, false), [InnerSize(INITIAL_SIZE)]);
        window.resize(INITIAL_SIZE * 1.5, 1.5, 1.0);
        assert!(draw(&window, &mut state, false).is_empty());
        let mut storage = Memory::default();
        state.save(&mut storage);
        let mut resumed = WindowState::load(Some(&storage));
        draw(&window, &mut resumed, false);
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
    fn manual_onboarding_resize_and_system_maximize_do_not_change_editor_size() {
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
