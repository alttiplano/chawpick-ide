use super::*;
use crate::test_support::Window;
use eframe::egui::Event;

const FRAME: Rect = Rect::from_min_max(pos2(24.0, 32.0), pos2(1176.0, 736.0));

#[test]
fn model_and_app_cells_have_ink_and_transparent_margins() {
    let sheet = eframe::icon_data::from_png_bytes(ICONS).unwrap();
    let width = SHEET_SIDE as usize;
    let cell = width / 4;
    assert_eq!((sheet.width, sheet.height), (width as u32, width as u32));
    for index in (0..LOGOS.len()).chain([MARK_CELL]) {
        let offset = index / 4 * cell * width + index % 4 * cell;
        let alpha = |x: usize, y: usize| sheet.rgba[(offset + y * width + x) * 4 + 3];
        assert!((0..cell).any(|y| (0..cell).any(|x| alpha(x, y) > 128)), "cell {index}");
        let last = cell - 1;
        assert!((0..cell).all(|i| alpha(i, 0) == 0 && alpha(i, last) == 0 && alpha(0, i) == 0 && alpha(last, i) == 0));
    }
}

#[test]
fn composition_uses_all_twelve_logos_across_three_balanced_depth_layers() {
    let mut cells = [false; 12];
    let mut counts = [0usize; 3];
    for spec in &LOGOS {
        assert!(spec.cell < 12);
        assert!(!cells[spec.cell], "duplicate cell {}", spec.cell);
        cells[spec.cell] = true;
        assert!((-8.0..=8.0).contains(&spec.angle_deg), "angle {}", spec.angle_deg);
        match spec.layer {
            DepthLayer::Background => {
                counts[0] += 1;
                assert!((0.55..=0.75).contains(&spec.opacity));
            }
            DepthLayer::Middle => {
                counts[1] += 1;
                assert!((0.75..=0.90).contains(&spec.opacity));
            }
            DepthLayer::Foreground => {
                counts[2] += 1;
                assert!((0.90..=1.00).contains(&spec.opacity));
            }
        }
    }
    assert!(cells.into_iter().all(|seen| seen));
    assert_eq!(counts, [4, 4, 4]);
}

#[test]
fn logos_enter_one_at_a_time_on_start_and_return() {
    for returning in [false, true] {
        let mut previous = 0;
        for frame in 0..=120 {
            let t = frame as f32 / 60.0;
            let visible = (0..LOGOS.len())
                .filter(|&i| logo_progress_at(false, returning, t, i) > 0.001)
                .count();
            assert!((previous..=previous + 1).contains(&visible));
            previous = visible;
        }
        assert_eq!(previous, LOGOS.len());
    }
}

#[test]
fn logos_come_into_focus_without_moving_the_two_layers_apart() {
    let mut scene = Logos::new(&Context::default(), None);
    let first = LOGOS[0].cell;
    let soft = soft_uv(first).min;
    let sharp = cell_uv(first).min;
    let mut draw = |fraction: f32| {
        scene.elapsed = (theme::START_LOGOS_START + fraction * theme::START_LOGO_DURATION) as f64;
        Arc::make_mut(&mut scene.mesh).clear();
        scene.build_logos(FRAME, &[], 0.0);
        scene.mesh.vertices.clone()
    };

    let early = draw(0.1);
    assert_eq!(early.len(), 4);
    assert_eq!(early[0].uv, soft);
    let middle = draw(0.5);
    assert_eq!(middle[0].uv, soft);
    assert_eq!(middle[4].uv, sharp);
    for i in 0..4 {
        assert_eq!(middle[i].pos, middle[i + 4].pos);
    }
    let late = draw(0.9);
    assert_eq!(late[0].uv, sharp);
    assert_ne!(late[4].uv, soft);
}

#[test]
fn settled_models_stay_still_and_stop_requesting_repaints() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let mut time = 0.0;
    let mut step = |dt| {
        time += dt;
        window.run_at(time, Vec::new(), |ui| {
            let scene = models.get_or_insert_with(|| Logos::new(ui.ctx(), None));
            scene.update(ui, FRAME, true);
            scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
        })
    };
    // Wait for the button to land before checking idle frames.
    for _ in 0..33 {
        step(0.1);
    }
    let first = step(0.1);
    let second = step(0.5);
    assert_eq!(second.repaint_delay, Duration::MAX);
    assert_eq!(first.shapes.len(), second.shapes.len());
    assert!(matches!(
        (&first.shapes[0].shape, &second.shapes[0].shape),
        (Shape::Mesh(a), Shape::Mesh(b)) if Arc::ptr_eq(a, b)
    ));
    // Once sharp, every logo emits a single 4-vertex quad (48 vertices total).
    let verts = match &second.shapes[0].shape {
        Shape::Mesh(mesh) => mesh.vertices.len(),
        other => panic!("expected single logo mesh, got {other:?}"),
    };
    assert_eq!(verts, 12 * 4);
}

#[test]
fn a_settled_logo_mesh_tracks_content_exclusions_and_the_exit() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let mut draw = |zones: &[Rect], exit| {
        window
            .run(Vec::new(), |ui| {
                let scene = models.get_or_insert_with(|| Logos::new(ui.ctx(), None));
                scene.update(ui, FRAME, false);
                if exit {
                    scene.depart(ui, FRAME, zones, 0.5);
                } else {
                    scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, zones);
                }
            })
            .shapes
    };
    let visible = draw(&[], false);
    assert!(draw(&[FRAME], false).is_empty());
    let restored = draw(&[], false);
    assert_eq!(visible, restored);
    assert_ne!(draw(&[], true), restored);
    assert_eq!(draw(&[], false), restored);
}

#[test]
fn parallax_respects_layer_limits_inertia_and_settles_back_to_neutral() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let mut time = 0.0;
    let step = |models: &mut Option<Logos>, time: &mut f64, dt: f64, events: Vec<Event>| {
        *time += dt;
        window.run_at(*time, events, |ui| {
            let scene = models.get_or_insert_with(|| Logos::new(ui.ctx(), None));
            scene.update(ui, FRAME, true);
            scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
        })
    };
    for _ in 0..30 {
        step(&mut models, &mut time, 0.1, Vec::new());
    }
    let neutral = models.as_ref().unwrap().logo_placements(FRAME, &[]);
    assert_eq!(neutral.len(), 12);

    // Move pointer to bottom-right corner of the frame: logos shift gently toward top-left.
    let corner = FRAME.right_bottom() - vec2(4.0, 4.0);
    step(&mut models, &mut time, 0.016, vec![Event::PointerMoved(corner)]);
    let first_offset = models.as_ref().unwrap().parallax_offset();
    // Smooth inertia: does not snap immediately to the full corner target on frame 1.
    assert!(
        first_offset.length() > 0.0 && first_offset.length() < 0.25,
        "{first_offset:?}"
    );

    for _ in 0..150 {
        step(&mut models, &mut time, 0.016, Vec::new());
    }
    let settled_corner = step(&mut models, &mut time, 0.016, Vec::new());
    assert_eq!(settled_corner.repaint_delay, Duration::MAX);

    let shifted = models.as_ref().unwrap().logo_placements(FRAME, &[]);
    for (before, after) in neutral.iter().zip(&shifted) {
        let delta = after.2 - before.2;
        assert!(delta.x < 0.0 && delta.y < 0.0, "expected opposite shift, got {delta:?}");
        let limit = before.1.max_parallax();
        assert!(
            delta.length() <= limit + 0.02,
            "{:?}: {} > {limit}",
            before.1,
            delta.length()
        );
        assert!(
            delta.length() >= limit * 0.90,
            "{:?}: {} too small",
            before.1,
            delta.length()
        );
    }

    // Pointer leaves the window: parallax glides smoothly back to neutral and stops repainting.
    step(&mut models, &mut time, 0.016, vec![Event::PointerGone]);
    let mid = models.as_ref().unwrap().parallax_offset();
    assert!(mid.length() > 0.1, "expected smooth return inertia");
    for _ in 0..160 {
        step(&mut models, &mut time, 0.016, Vec::new());
    }
    let back = step(&mut models, &mut time, 0.016, Vec::new());
    assert_eq!(back.repaint_delay, Duration::MAX);
    assert_eq!(models.as_ref().unwrap().parallax_offset(), Vec2::ZERO);
}

#[test]
fn reduced_motion_and_paused_disable_parallax_and_settle_immediately() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let corner = FRAME.right_bottom() - vec2(10.0, 10.0);
    // Let egui finish its initial texture-upload settle passes, then verify zero repaints.
    for (time, events) in [(0.0, vec![Event::PointerMoved(corner)]), (0.1, Vec::new())] {
        window.run_at(time, events, |ui| {
            let scene = models.get_or_insert_with(|| Logos::new(ui.ctx(), Some(0.5)));
            let intro = scene.update(ui, FRAME, false);
            assert_eq!(intro.mark, 1.0);
            assert_eq!(intro.headline_line1, 1.0);
            assert_eq!(intro.headline_line2, 1.0);
            assert_eq!(intro.button, 1.0);
            assert!(intro.wave_progress.is_none());
            assert_eq!(intro.reveal_left, FRAME.left());
            scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
        });
    }
    let out = window.run_at(0.5, Vec::new(), |ui| {
        let scene = models.as_mut().unwrap();
        scene.update(ui, FRAME, false);
        scene.paint(ui, FRAME, Palette::of(ui.ctx()), None, &[]);
    });
    assert_eq!(out.repaint_delay, Duration::MAX);
    assert_eq!(models.as_ref().unwrap().parallax_offset(), Vec2::ZERO);
}

fn advance_models(
    window: &Window,
    models: &mut Option<Logos>,
    time: &mut f64,
    steps: usize,
) -> (IntroState, crate::test_support::Output) {
    let mut last = None;
    for _ in 0..steps.max(1) {
        *time += 0.05;
        let mut state = IntroState::settled(FRAME);
        let out = window.run_at(*time, Vec::new(), |ui| {
            let scene = models.get_or_insert_with(|| Logos::new(ui.ctx(), Some(0.5)));
            state = scene.update(ui, FRAME, true);
            scene.paint(ui, FRAME, Palette::of(ui.ctx()), Some((FRAME.center(), 52.0)), &[]);
        });
        last = Some((state, out));
    }
    last.unwrap()
}

#[test]
fn entrance_timeline_follows_choreography() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let mut time = 0.0;

    // Frame 0 initializes last_frame without advancing elapsed.
    let (s0, _) = advance_models(&window, &mut models, &mut time, 1);
    assert!((s0.reveal_left - FRAME.center().x).abs() < 0.1);
    assert!(s0.divider_alpha > 0.99);
    assert!(s0.wave_progress.is_none());
    assert_eq!(
        (s0.mark, s0.headline_line1, s0.headline_line2, s0.button),
        (0.0, 0.0, 0.0, 0.0)
    );
    assert!(models.as_ref().unwrap().logo_placements(FRAME, &[]).is_empty());

    // 0.45 s: manta expanding, contour wave active, logos not yet started.
    let (s, _) = advance_models(&window, &mut models, &mut time, 9);
    assert!(s.reveal_left > FRAME.left() && s.reveal_left < FRAME.center().x);
    assert!(s.wave_progress.is_some());
    assert!(models.as_ref().unwrap().logo_placements(FRAME, &[]).is_empty());

    // 0.70 s: expansion done, wave still active, early logos entering, mark hidden.
    let (s, _) = advance_models(&window, &mut models, &mut time, 5);
    assert_eq!(s.reveal_left, FRAME.left());
    assert!(s.wave_progress.is_some());
    assert_eq!(models.as_ref().unwrap().logo_placements(FRAME, &[]).len(), 3);
    assert_eq!(s.mark, 0.0);

    // 1.00 s: wave finished, mark revealing, headline hidden.
    let (s, _) = advance_models(&window, &mut models, &mut time, 6);
    assert!(s.wave_progress.is_none());
    assert!(s.mark > 0.0 && s.mark < 1.0);
    assert_eq!((s.headline_line1, s.headline_line2, s.button), (0.0, 0.0, 0.0));

    // 1.25 s: Line 1 revealing ahead of Line 2; button hidden.
    let (s, _) = advance_models(&window, &mut models, &mut time, 5);
    assert!(s.headline_line1 > 0.0 && s.headline_line2 == 0.0);
    assert_eq!(s.button, 0.0);

    // 1.45 s: all 12 logos present, Line 2 revealing, button hidden.
    let (s, _) = advance_models(&window, &mut models, &mut time, 4);
    assert_eq!(models.as_ref().unwrap().logo_placements(FRAME, &[]).len(), 12);
    assert!(s.headline_line2 > 0.0);
    assert_eq!(s.button, 0.0);
}

#[test]
fn button_reflection_finishes_before_the_hop() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let mut time = 0.0;

    // 1.70 s: mark settled, button rising in.
    let (s, _) = advance_models(&window, &mut models, &mut time, 35);
    assert_eq!(s.button_hop, 0.0);
    assert!(s.reflection.is_some_and(|t| t > 0.0 && t < 0.25));
    assert_eq!(s.mark, 1.0);
    assert!(s.button > 0.0 && s.button < 1.0);

    // Past 2.00 s: everything settled and sharp (12 logos + 1 mark = 13 quads).
    let (s, out) = advance_models(&window, &mut models, &mut time, 7);
    assert_eq!(s.button_hop, 0.0);
    assert!(s.reflection.is_some_and(|t| t > 0.5 && t < 0.75));
    assert_eq!(
        (s.mark, s.headline_line1, s.headline_line2, s.button),
        (1.0, 1.0, 1.0, 1.0)
    );
    let verts = match &out.shapes[0].shape {
        Shape::Mesh(mesh) => mesh.vertices.len(),
        other => panic!("expected single mesh, got {other:?}"),
    };
    assert_eq!(verts, 13 * 4);

    // Only the button moves while the settled logo mesh stays cached.
    let (sweep, during) = advance_models(&window, &mut models, &mut time, 3);
    assert_eq!(sweep.button_hop, 0.0);
    assert!(sweep.reflection.is_some_and(|t| t > 0.75 && t < 1.0));
    assert!(matches!(
        (&out.shapes[0].shape, &during.shapes[0].shape),
        (Shape::Mesh(a), Shape::Mesh(b)) if Arc::ptr_eq(a, b)
    ));
    let (pause, _) = advance_models(&window, &mut models, &mut time, 3);
    assert_eq!((pause.button_hop, pause.reflection), (0.0, None));
    let (peak, _) = advance_models(&window, &mut models, &mut time, 6);
    assert!(peak.button_hop > 0.99);
    assert_eq!(peak.reflection, None);
    let (done, _) = advance_models(&window, &mut models, &mut time, 6);
    assert!(models.as_ref().unwrap().is_settled());
    assert_eq!((done.button_hop, done.reflection), (0.0, None));
}

#[test]
fn return_from_waiting_skips_expansion_and_wave() {
    let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
    let mut models = None;
    let mut time = 0.0;
    advance_models(&window, &mut models, &mut time, 65);
    assert!(models.as_ref().unwrap().is_settled());

    models.as_mut().unwrap().return_from_waiting();
    assert!(!models.as_ref().unwrap().is_settled());
    let (r0, _) = advance_models(&window, &mut models, &mut time, 1);
    assert_eq!(r0.reveal_left, FRAME.left());
    assert_eq!(r0.divider_alpha, 0.0);
    assert!(r0.wave_progress.is_none());
    assert_eq!((r0.button_hop, r0.reflection), (0.0, None));
    advance_models(&window, &mut models, &mut time, 14);
    assert!(models.as_ref().unwrap().is_settled());
}

#[test]
fn glass_tiles_stay_untinted_in_light_and_dark_while_mark_follows_foreground() {
    for pref in [egui::ThemePreference::Dark, egui::ThemePreference::Light] {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let mut models = None;
        let out = window.run(Vec::new(), |ui| {
            ui.ctx().set_theme(pref);
            let palette = Palette::of(ui.ctx());
            let scene = models.get_or_insert_with(|| Logos::new(ui.ctx(), None));
            scene.update(ui, FRAME, false);
            scene.paint(ui, FRAME, palette, Some((FRAME.center(), 52.0)), &[]);
        });
        let Shape::Mesh(mesh) = &out.shapes[0].shape else {
            panic!("expected single logo mesh");
        };
        assert_eq!(mesh.vertices.len(), 13 * 4);
        for (i, spec) in LOGOS.iter().enumerate() {
            assert_eq!(
                mesh.vertices[i * 4].color,
                Color32::WHITE.gamma_multiply(spec.opacity),
                "{pref:?} logo {i}"
            );
        }
        let expected_mark = if pref == egui::ThemePreference::Dark {
            Color32::from_rgb(0xff, 0xff, 0xff)
        } else {
            Color32::from_rgb(0x3c, 0x3c, 0x40)
        };
        assert_eq!(mesh.vertices[12 * 4].color, expected_mark, "{pref:?} mark");
    }
}
