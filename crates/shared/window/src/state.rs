use eframe::egui::{Context, Pos2, Rect, Vec2, ViewportCommand, pos2, vec2};

pub const INITIAL_SIZE: Vec2 = vec2(1200.0, 760.0);
pub const MIN_SIZE: Vec2 = vec2(640.0, 400.0);
// Preserve the storage key used by existing installations.
const MAIN_LAYOUT_KEY: &str = "editor_before_onboarding";
const MAIN_POSITION_KEY: &str = "editor_position_before_onboarding";
const RESTORE_GRACE_SECONDS: f64 = 0.5;

#[derive(Debug, PartialEq)]
pub enum SetupWindow {
    Current,
    AwaitRestore,
    Reopen(Vec2),
}

#[derive(Default)]
pub struct WindowState {
    // eframe persists the visible window. Keep the main layout while a temporary view is active.
    saved_main: Option<(Vec2, bool)>,
    startup_size: Option<Vec2>,
    normal_size: Option<Vec2>,
    normal_position: Option<Pos2>,
    temporary_active: bool,
    editor_visible: bool,
    awaiting_unmaximize: bool,
    maximize_after_frame: Option<u64>,
    retry_minimum_until: f64,
}

impl WindowState {
    pub fn load(storage: Option<&dyn eframe::Storage>, startup_size: Option<Vec2>) -> Self {
        let saved_main = storage
            .and_then(|storage| eframe::get_value::<(Vec2, bool)>(storage, MAIN_LAYOUT_KEY))
            .filter(|(size, _)| size.is_finite() && size.x >= MIN_SIZE.x && size.y >= MIN_SIZE.y);
        let normal_position = storage
            .filter(|_| saved_main.is_some())
            .and_then(|storage| eframe::get_value::<Pos2>(storage, MAIN_POSITION_KEY))
            .filter(|position| position.is_finite());
        Self {
            saved_main,
            startup_size: startup_size
                .filter(|size| size.is_finite())
                .map(|size| size.max(MIN_SIZE)),
            normal_size: saved_main.map(|(size, _)| size),
            normal_position,
            ..Self::default()
        }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Some(main) = self.saved_main {
            eframe::set_value(storage, MAIN_LAYOUT_KEY, &main);
        } else if storage.get_string(MAIN_LAYOUT_KEY).is_some() {
            storage.remove_string(MAIN_LAYOUT_KEY);
        }
        if let Some(position) = self.saved_main.and(self.normal_position) {
            eframe::set_value(storage, MAIN_POSITION_KEY, &position);
        } else if storage.get_string(MAIN_POSITION_KEY).is_some() {
            storage.remove_string(MAIN_POSITION_KEY);
        }
    }

    /// Preserve the editor layout and choose how to present onboarding on this desktop.
    pub fn apply_temporary_layout(&mut self, ctx: &Context, frame: &eframe::Frame) -> SetupWindow {
        #[cfg(target_os = "linux")]
        let wayland = {
            use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
            frame
                .window_handle()
                .is_ok_and(|h| matches!(h.as_raw(), RawWindowHandle::Wayland(_)))
        };
        #[cfg(not(target_os = "linux"))]
        let wayland = false;
        self.temporary_layout(ctx, frame, wayland)
    }

    fn temporary_layout(&mut self, ctx: &Context, frame: &eframe::Frame, wayland: bool) -> SetupWindow {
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
            return SetupWindow::AwaitRestore;
        }
        let entering = !self.temporary_active;
        if entering {
            let restore_maximized = maximized || self.maximize_after_frame.is_some();
            self.maximize_after_frame = None;
            let normal = if restore_maximized {
                self.normal_size.or(self.startup_size).unwrap_or(INITIAL_SIZE)
            } else {
                size.max(MIN_SIZE)
            };
            self.saved_main.get_or_insert((normal, restore_maximized));
            self.temporary_active = true;
        }

        // Restoring the old Wayland surface would briefly expose it at its previous position.
        if wayland && self.editor_visible && !ctx.input(|i| i.viewport().close_requested()) {
            self.editor_visible = false;
            self.temporary_active = false;
            self.awaiting_unmaximize = false;
            return SetupWindow::Reopen(temporary_size(monitor));
        }
        if entering {
            buttons(ctx, false);
        }

        // Some compositors ignore size requests until the unmaximize has taken effect.
        if maximized {
            if !self.awaiting_unmaximize {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                ctx.request_repaint();
                self.awaiting_unmaximize = true;
            }
            return SetupWindow::Current;
        }

        // When the IDE launched maximized, this is our first chance to see its normal geometry.
        if self.awaiting_unmaximize
            && self.normal_size.is_none()
            && let Some((normal, true)) = &mut self.saved_main
        {
            *normal = size.max(MIN_SIZE);
            self.normal_size = Some(*normal);
            self.normal_position = ctx.input(|i| outer_position(i.viewport().outer_rect));
        }

        self.editor_visible = false;
        let initial_placement = entering || self.awaiting_unmaximize;
        if initial_placement {
            self.retry_minimum_until = now + RESTORE_GRACE_SECONDS;
            self.awaiting_unmaximize = false;
        } else {
            // Some compositors restore the minimum late. Retry once, before any manual resize.
            if now >= self.retry_minimum_until {
                return SetupWindow::Current;
            }
            if ctx.input(|i| i.pointer.any_pressed()) {
                self.retry_minimum_until = 0.0;
                return SetupWindow::Current;
            }
            if (size - MIN_SIZE).length() > 1.0 {
                return SetupWindow::Current;
            }
            self.retry_minimum_until = 0.0;
        }

        let placement = if initial_placement {
            Placement::Center
        } else {
            Placement::Keep
        };
        apply_layout(ctx, frame, temporary_size(monitor), placement);
        SetupWindow::Current
    }

    /// Restore the main layout on return and track subsequent moves and resizes.
    pub fn apply_main_layout(&mut self, ctx: &Context, frame: &eframe::Frame) {
        self.editor_visible = true;
        if let Some(resized) = self.maximize_after_frame {
            if ctx.cumulative_frame_nr() > resized {
                self.maximize_after_frame = None;
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            return;
        }
        if let Some((size, maximized)) = self.saved_main.take() {
            self.temporary_active = false;
            self.awaiting_unmaximize = false;
            self.retry_minimum_until = 0.0;
            self.normal_size = Some(size);
            buttons(ctx, true);
            let target = apply_layout(ctx, frame, size, Placement::Restore(self.normal_position));
            if maximized {
                // Wayland needs a frame at the normal size or it may restore the onboarding size later.
                if ctx
                    .input(|i| i.viewport().outer_rect.is_none() && (target - i.viewport_rect().size()).length() > 1.0)
                {
                    self.maximize_after_frame = Some(ctx.cumulative_frame_nr());
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                }
            }
            return;
        }
        ctx.input(|i| {
            let v = i.viewport();
            if v.maximized != Some(true) && v.minimized != Some(true) && v.fullscreen != Some(true) {
                self.normal_size = Some(i.viewport_rect().size().max(MIN_SIZE));
                self.normal_position = outer_position(v.outer_rect);
            }
        });
    }
}

// ----------------------------- MARK: Monitor geometry

enum Placement {
    Center,
    Keep,
    Restore(Option<Pos2>),
}

fn outer_position(outer: Option<Rect>) -> Option<Pos2> {
    outer.filter(|r| r.is_finite() && r.is_positive()).map(|r| r.min)
}

fn apply_layout(ctx: &Context, frame: &eframe::Frame, size: Vec2, placement: Placement) -> Vec2 {
    let (current, monitor, outer, decorations) = ctx.input(|i| {
        let v = i.viewport();
        let decorations = v.outer_rect.zip(v.inner_rect).map_or(Vec2::ZERO, |(outer, inner)| {
            (outer.size() - inner.size()).max(Vec2::ZERO)
        });
        (
            i.viewport_rect().size(),
            valid_monitor(v.monitor_size),
            outer_position(v.outer_rect),
            decorations,
        )
    });
    let target = monitor.map_or(size, |m| size.min(m - decorations).max(MIN_SIZE));
    if matches!(placement, Placement::Restore(_)) || (target - current).length() > 1.0 {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(target));
        ctx.request_repaint();
    }
    let preferred = match placement {
        Placement::Keep => return target,
        Placement::Center => None,
        Placement::Restore(position) => position,
    };
    // Wayland owns placement and does not expose global window coordinates.
    let (Some(outer), Some(monitor)) = (outer, monitor) else {
        return target;
    };
    let Some(display) = frame.winit_window().and_then(|window| window.current_monitor()) else {
        return target;
    };
    // egui reports the monitor size in points, but only winit knows its desktop origin.
    let origin = display.position();
    let bounds = Rect::from_min_size(pos2(origin.x as f32, origin.y as f32) / ctx.pixels_per_point(), monitor);
    let position = window_position(bounds, target + decorations, preferred);
    if position.distance(outer) > 1.0 {
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(position));
    }
    target
}

fn window_position(monitor: Rect, outer_size: Vec2, preferred: Option<Pos2>) -> Pos2 {
    let space = (monitor.size() - outer_size).max(Vec2::ZERO);
    preferred
        .filter(|&pos| monitor.intersect(Rect::from_min_size(pos, outer_size)).is_positive())
        .map_or(monitor.min + space * 0.5, |pos| {
            pos.clamp(monitor.min, monitor.min + space)
        })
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
    use std::collections::HashMap;

    use super::*;
    use crate::test_support::Window;
    use ViewportCommand::{EnableButtons, InnerSize, Maximized};
    use eframe::Storage;

    #[derive(Default)]
    struct Memory(HashMap<String, String>);

    impl Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    fn draw(window: &Window, state: &mut WindowState, main: bool) -> Vec<ViewportCommand> {
        let frame = eframe::Frame::_new_kittest();
        window
            .run(Vec::new(), |ui| {
                if main {
                    state.apply_main_layout(ui.ctx(), &frame);
                } else {
                    state.apply_temporary_layout(ui.ctx(), &frame);
                }
            })
            .commands
    }

    fn wayland_setup(window: &Window, state: &mut WindowState) -> SetupWindow {
        let mut placement = SetupWindow::Current;
        window.run(vec![], |ui| {
            placement = state.temporary_layout(ui.ctx(), &eframe::Frame::_new_kittest(), true);
        });
        placement
    }

    #[test]
    fn wayland_replaces_only_on_return_from_the_editor_and_preserves_manual_changes() {
        let mut state = WindowState::default();
        let mut window = Window::new(INITIAL_SIZE, 1., 1.);
        assert_eq!(wayland_setup(&window, &mut state), SetupWindow::Current);
        draw(&window, &mut state, true);
        let normal = vec2(1050., 690.);
        window.resize(normal, 1., 1.);
        draw(&window, &mut state, true);
        for maximized in [false, true] {
            window.set_maximized(maximized);
            if maximized {
                window.resize(vec2(1920., 1048.), 1., 1.);
            }
            draw(&window, &mut state, true);
            assert_eq!(wayland_setup(&window, &mut state), SetupWindow::Reopen(INITIAL_SIZE));
            assert_eq!(state.saved_main, Some((normal, maximized)));

            window = Window::new(INITIAL_SIZE, 1., 1.);
            assert_eq!(wayland_setup(&window, &mut state), SetupWindow::Current);
            window.resize(vec2(830., 540.), 1., 1.);
            assert_eq!(wayland_setup(&window, &mut state), SetupWindow::Current);
            assert_eq!(state.saved_main, Some((normal, maximized)));
            assert!(draw(&window, &mut state, true).contains(&InnerSize(normal)));
            window.resize(normal, 1., 1.);
            assert_eq!(draw(&window, &mut state, true).contains(&Maximized(true)), maximized);
        }
    }

    #[test]
    fn wayland_reopens_directly_when_started_maximized() {
        for startup in [Some(vec2(950., 610.)), None] {
            let mut state = WindowState::load(None, startup);
            let window = Window::new(vec2(1920., 1048.), 1., 1.);
            window.set_maximized(true);
            draw(&window, &mut state, true);
            let output = window.run(vec![], |ui| {
                let placement = state.temporary_layout(ui.ctx(), &eframe::Frame::_new_kittest(), true);
                assert_eq!(placement, SetupWindow::Reopen(INITIAL_SIZE));
            });
            assert!(output.commands.is_empty());
            assert_eq!(state.saved_main, Some((startup.unwrap_or(INITIAL_SIZE), true)));
        }
    }

    #[test]
    fn closing_at_sign_out_never_opens_a_replacement_window() {
        let mut state = WindowState::default();
        let window = Window::new(INITIAL_SIZE, 1., 1.);
        draw(&window, &mut state, true);
        window.run(vec![], |ui| {
            ui.ctx().input_mut(|i| {
                i.raw
                    .viewports
                    .get_mut(&eframe::egui::ViewportId::ROOT)
                    .unwrap()
                    .events
                    .push(eframe::egui::ViewportEvent::Close)
            });
            assert_eq!(
                state.temporary_layout(ui.ctx(), &eframe::Frame::_new_kittest(), true),
                SetupWindow::Current
            );
        });
    }

    #[test]
    fn restores_the_layout_saved_before_the_window_crate_was_extracted() {
        let mut storage = Memory::default();
        let size = vec2(980., 680.);
        eframe::set_value(&mut storage, "editor_before_onboarding", &(size, true));

        let mut state = WindowState::load(Some(&storage), None);
        let mut window = Window::new(INITIAL_SIZE, 1., 1.);
        let commands = draw(&window, &mut state, true);
        assert!(commands.contains(&InnerSize(size)));
        assert!(!commands.contains(&Maximized(true)));
        window.resize(size, 1., 1.);
        assert_eq!(draw(&window, &mut state, true), [Maximized(true)]);
        assert!(draw(&window, &mut state, true).is_empty());
        state.save(&mut storage);
        assert!(storage.0.is_empty());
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
    fn centers_the_target_size_on_the_current_monitor() {
        let monitor = Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.));
        assert_eq!(window_position(monitor, INITIAL_SIZE, None), pos2(360., 160.));
        let left = monitor.translate(vec2(-1920., 100.));
        assert_eq!(window_position(left, INITIAL_SIZE, None), pos2(-1560., 260.));
        assert_eq!(
            window_position(left, INITIAL_SIZE + vec2(0., 30.), None),
            pos2(-1560., 245.)
        );
    }

    #[test]
    fn fits_restored_position_to_the_active_monitor_if_the_desktop_changed() {
        let monitor = Rect::from_min_size(pos2(1920., 0.), vec2(1600., 900.));
        let normal = pos2(2130., 90.);
        assert_eq!(window_position(monitor, INITIAL_SIZE, Some(normal)), normal);
        assert_eq!(
            window_position(monitor, INITIAL_SIZE, Some(pos2(2800., 410.))),
            pos2(2320., 140.)
        );
        assert_eq!(
            window_position(monitor, INITIAL_SIZE, Some(Pos2::ZERO)),
            pos2(2120., 70.)
        );
        assert_eq!(
            window_position(Rect::from_min_size(normal, MIN_SIZE), INITIAL_SIZE, None),
            normal
        );
    }

    #[test]
    fn saves_only_the_normal_ide_position_even_after_maximizing_and_restarting() {
        let mut window = Window::new(vec2(1500., 900.), 1.5, 1.);
        let mut state = WindowState::default();
        let normal = pos2(-1420., 110.);
        let frame = eframe::Frame::_new_kittest();
        let place = |window: &Window, state: &mut WindowState, pos, main| {
            window
                .run(Vec::new(), |ui| {
                    ui.ctx().input_mut(|i| {
                        let v = i.raw.viewports.get_mut(&eframe::egui::ViewportId::ROOT).unwrap();
                        v.outer_rect = Some(Rect::from_min_size(pos, window.screen().size()));
                        v.monitor_size = Some(vec2(1600., 900.));
                    });
                    if main {
                        state.apply_main_layout(ui.ctx(), &frame);
                    } else {
                        state.apply_temporary_layout(ui.ctx(), &frame);
                    }
                })
                .commands
        };
        place(&window, &mut state, normal, true);
        window.set_maximized(true);
        window.resize(vec2(2400., 1350.), 1.5, 1.);
        place(&window, &mut state, pos2(-1600., 0.), true);
        assert!(place(&window, &mut state, pos2(-1600., 0.), false).contains(&Maximized(false)));
        window.set_maximized(false);
        window.resize(INITIAL_SIZE * 1.5, 1.5, 1.);
        place(&window, &mut state, normal, false);
        assert!(place(&window, &mut state, pos2(-1210., 25.), false).is_empty());
        let mut storage = Memory::default();
        state.save(&mut storage);
        let mut resumed = WindowState::load(Some(&storage), None);
        assert_eq!(resumed.normal_position, Some(normal));
        assert_eq!(resumed.saved_main, Some((vec2(1000., 600.), true)));
        draw(&window, &mut resumed, true);
        resumed.save(&mut storage);
        assert!(storage.0.is_empty());
    }

    #[test]
    fn launched_maximized_remembers_the_size_reported_after_unmaximizing() {
        let mut window = Window::new(vec2(1920., 1048.), 1., 1.);
        let mut state = WindowState::default();
        window.set_maximized(true);
        draw(&window, &mut state, true);
        draw(&window, &mut state, false);
        window.set_maximized(false);
        let normal = vec2(930., 610.);
        window.resize(normal, 1., 1.);
        assert_eq!(draw(&window, &mut state, false), [InnerSize(INITIAL_SIZE)]);
        window.resize(INITIAL_SIZE, 1., 1.);
        let restore = draw(&window, &mut state, true);
        assert!(restore.contains(&InnerSize(normal)));
        assert!(!restore.contains(&Maximized(true)));
        window.resize(normal, 1., 1.);
        assert_eq!(draw(&window, &mut state, true), [Maximized(true)]);
    }

    #[test]
    fn returning_to_onboarding_cancels_a_pending_maximize() {
        let mut window = Window::new(vec2(1920., 1048.), 1., 1.);
        let mut state = WindowState::default();
        window.set_maximized(true);
        draw(&window, &mut state, false);
        window.set_maximized(false);
        window.resize(INITIAL_SIZE, 1., 1.);
        draw(&window, &mut state, false);
        window.resize(MIN_SIZE, 1., 1.);
        assert!(!draw(&window, &mut state, true).contains(&Maximized(true)));
        assert!(!draw(&window, &mut state, false).contains(&Maximized(true)));
        window.resize(INITIAL_SIZE, 1., 1.);
        assert!(draw(&window, &mut state, false).is_empty());
        assert!(draw(&window, &mut state, true).contains(&Maximized(true)));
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
        assert!(draw(&window, &mut state, true).contains(&InnerSize(INITIAL_SIZE)));
        window.resize(INITIAL_SIZE, 1., 1.);
        assert_eq!(draw(&window, &mut state, true), [Maximized(true)]);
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
        window.run(vec![press], |ui| {
            state.apply_temporary_layout(ui.ctx(), &eframe::Frame::_new_kittest());
        });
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
        let output = window.run_at(2.0, Vec::new(), |ui| {
            state.apply_temporary_layout(ui.ctx(), &eframe::Frame::_new_kittest());
        });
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
        let mut resumed = WindowState::load(Some(&storage), None);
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
            ]
        );
        window.resize(normal * 1.5, 1.5, 1.);
        assert_eq!(draw(&window, &mut resumed, true), [Maximized(true)]);
        resumed.save(&mut storage);
        assert!(storage.0.is_empty());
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
