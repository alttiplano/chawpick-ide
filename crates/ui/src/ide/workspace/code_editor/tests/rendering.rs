use super::*;

fn reader_with_minimap_barrier() -> (Reader, impl Fn()) {
    // A single worker runs the barrier after the minimap has requested its final repaint.
    let executor = app_tasks::Executor::new(1);
    let barrier = executor.group(app_tasks::Priority::Background, 1);
    let reader = Reader {
        executor,
        ..Default::default()
    };
    (reader, move || {
        let (done, drained) = std::sync::mpsc::channel();
        barrier.submit(move |_| done.send(()).unwrap()).unwrap();
        drained.recv_timeout(Duration::from_secs(5)).unwrap();
    })
}

#[test]
fn visible_rows_follow_focus_resize_font_and_scroll_without_idle_frames() {
    let text = "first\n".to_owned() + &"中\tbody\n".repeat(10_000) + "last";
    let mut session = session(&text);
    let document = session.active_mut().unwrap();
    for (theme, scale) in [
        (egui::Theme::Light, 1.),
        (egui::Theme::Dark, 2.),
        (egui::Theme::Dark, 1.),
        (egui::Theme::Light, 2.),
    ] {
        let mut window = Window::new(crate::INITIAL_SIZE * scale, scale, 1.);
        window.set_theme(theme);
        app_design::theme::fonts::install(window.context(), app_preferences::Typography::default());
        let (mut reader, wait_for_minimap) = reader_with_minimap_barrier();
        for (size, font) in [(crate::INITIAL_SIZE, 12), (crate::MIN_SIZE, 20)] {
            window.resize(size * scale, scale, 1.);
            for language in Language::ALL {
                let mut draw = |events| {
                    window.run(events, |ui| {
                        egui::CentralPanel::default().show(ui, |ui| reader.show(ui, language, document, font));
                    })
                };
                let first = draw(vec![]);
                let area = find(&first.widgets, language.text(Text::CodeEditor)).rect;
                assert!(window.screen().contains_rect(area));
                assert!(ink(&first).any(|(s, _)| s == "first"));
                assert!(ink(&first).count() < 160);
                assert!(!ink(&first).any(|(s, _)| s == "last"));
                draw(pointer(area.center(), Some(true)));
                draw(pointer(area.center(), Some(false)));
                let page = draw(press(Key::PageDown));
                assert!(!ink(&page).any(|(s, _)| s == "first"));
                let end = draw(modified(Key::End, PRIMARY_MODIFIER));
                assert!(ink(&end).any(|(s, p)| s == "last" && area.contains(p)));
                assert!(ink(&end).any(|(s, _)| s == "10002"));
                draw(modified(Key::Home, PRIMARY_MODIFIER));
                wait_for_minimap();
                for _ in 0..8 {
                    draw(vec![]);
                }
                let idle = draw(vec![]);
                assert!(ink(&idle).any(|(s, _)| s == "first"));
                assert_eq!(idle.repaint_delay, Duration::MAX);
            }
        }
    }
}

#[test]
fn line_number_gap_stays_clear_and_clicks_select_the_line_start() {
    for (lines, size, scale) in [
        (2, 12, 1.),
        (9, 14, 1.5),
        (10, 14, 1.5),
        (10, 14, 2.),
        (99, 20, 1.),
        (100, 20, 1.),
    ] {
        let mut docs = session(&"abcd\n".repeat(lines - 1));
        let doc = docs.active_mut().unwrap();
        let window = Window::new(crate::MIN_SIZE * scale, scale, 1.);
        let mut reader = Reader::default();
        let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, size));
        let out = draw(vec![]);
        let bounds = |label: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let number = bounds("1");
        let stride = bounds("2").center().y - number.center().y;
        let height = window
            .context()
            .fonts_mut(|fonts| fonts.row_height(&FontId::monospace(size.into())));
        assert!((stride - (height + 5.).ceil()).abs() <= 1.);
        let code = bounds("abcd");
        assert!((code.left() - number.right() - 28.).abs() <= 1.);
        let gap = pos2(code.left() - 14., bounds("2").center().y);
        draw(pointer(code.center(), Some(true)));
        draw(pointer(code.center(), Some(false)));
        draw(pointer(gap, Some(true)));
        draw(pointer(gap, Some(false)));
        assert_eq!(reader.selection.range(), 5..5);
    }
}

#[test]
fn active_row_has_no_side_marker_and_bands_align_for_tabs_and_spaces() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let mut session = session("first\n\t\titem\n        item");
        let doc = session.active_mut().unwrap();
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut reader = Reader {
            focus: true,
            ..Default::default()
        };
        let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        draw(vec![]);
        let mut previous: Option<f32> = None;
        for line in ["\t\titem", "        item"] {
            let frame = draw(press(Key::ArrowDown));
            let colors = app_design::theme::syntax::Syntax::of(window.context());
            let fill = match theme {
                egui::Theme::Dark => egui::Color32::from_white_alpha(5),
                egui::Theme::Light => colors.line_fill,
            };
            let row = frame
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
                    _ => None,
                })
                .unwrap();
            let start = ink(&frame).find(|(s, _)| *s == line).unwrap().1;
            assert!(row.contains(start));
            let mut bands = Vec::new();
            for item in &frame.shapes {
                match &item.shape {
                    egui::Shape::Rect(r) if r.rect.y_range() == row.y_range() => {
                        assert!(r.rect.left() >= row.left(), "unexpected side marker");
                        if [colors.indent_fill(0), colors.indent_fill(1)].contains(&r.fill) {
                            bands.push(r.rect);
                        }
                    }
                    egui::Shape::LineSegment { points, .. } if points[0].x >= row.left() => {
                        assert_ne!([points[0].y, points[1].y], [row.top(), row.bottom()]);
                    }
                    _ => {}
                }
            }
            assert_eq!(bands.len(), 2);
            if let Some(x) = previous {
                assert!((bands[1].left() - x).abs() <= 1.);
            }
            previous = Some(bands[1].left());
        }
    }
}

#[test]
fn caret_pulses_from_the_center_and_resets_on_input() {
    let mut docs = session("abc");
    let doc = docs.active_mut().unwrap();
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let (mut reader, wait_for_minimap) = reader_with_minimap_barrier();
    reader.focus = true;
    let mut draw = |time, events, animate| {
        reader.animate_overlays = animate;
        let frame = window.run_at(time, events, |ui| reader.show(ui, Language::English, doc, 14));
        let color = app_design::theme::syntax::Syntax::of(window.context()).caret;
        let rect = frame.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Rect(r) if r.fill == color => Some(r.rect),
            _ => None,
        });
        (rect, frame.repaint_delay)
    };
    let full = draw(0., vec![], true).0.unwrap();
    assert_eq!(full.width(), 2.);
    let shrinking = draw(0.75, vec![], true).0.unwrap();
    let small = draw(0.9, vec![], true).0.unwrap();
    assert_eq!(small.center(), full.center());
    assert_eq!(small.width(), full.width());
    assert!((small.height() / full.height() - 0.33).abs() < 0.001);
    assert!(small.height() < shrinking.height() && shrinking.height() < full.height());
    assert_eq!(draw(1.05, vec![], true).0.unwrap(), shrinking);
    assert_eq!(draw(1.2, vec![], true).0.unwrap(), full);
    for (time, events) in [
        (2.1, press(Key::ArrowRight)),
        (2.44, vec![egui::Event::Text("x".into())]),
    ] {
        let moved = draw(time, events, true).0.unwrap();
        assert_eq!(moved.height(), full.height());
        assert!(moved.left() > full.left());
    }
    assert!(
        draw(2.5, modified(Key::ArrowRight, egui::Modifiers::SHIFT), true)
            .0
            .is_none()
    );
    draw(2.6, press(Key::ArrowLeft), true);
    wait_for_minimap();
    window.set_occluded(true);
    for step in 1..=8 {
        draw(2.6 + step as f64 * 0.1, vec![], true);
    }
    assert_eq!(draw(3.5, vec![], true).1, Duration::MAX);
    window.set_occluded(false);
    let (fixed, delay) = draw(4.32, vec![], false);
    assert_eq!(fixed.unwrap().height(), full.height());
    assert_eq!(delay, Duration::MAX);
}

#[test]
fn minimap_highlights_on_hover_and_marks_the_left_edge_only_while_pressed() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut docs = session(&"body\n".repeat(300));
        let doc = docs.active_mut().unwrap();
        let mut reader = Reader::default();
        let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
        let idle = draw(vec![]);
        let map = find(&idle.widgets, "Minimap").rect;
        let accent = app_design::theme::syntax::Syntax::of(window.context()).active_number;
        let overlay = |out: &Output| {
            let has = |width, opacity| {
                out.shapes.iter().any(|item| {
                    matches!(&item.shape,
                        egui::Shape::Rect(r) if r.rect.left() == map.left() && r.rect.width() == width
                            && r.fill == accent.gamma_multiply(opacity)
                    )
                })
            };
            (has(map.width(), 0.18), has(2., 0.65))
        };
        assert_eq!(overlay(&idle), (false, false));
        let inside = map.center();
        let outside = inside - vec2(map.width(), 20.);
        assert_eq!(overlay(&draw(pointer(inside, None))), (true, false));
        assert_eq!(overlay(&draw(pointer(inside, Some(true)))), (true, true));
        assert_eq!(overlay(&draw(pointer(outside, None))), (true, true));
        assert_eq!(overlay(&draw(pointer(outside, Some(false)))), (false, false));
        assert_eq!(overlay(&draw(pointer(inside, Some(true)))), (true, true));
        assert_eq!(overlay(&draw(pointer(inside, Some(false)))), (true, false));
        assert_eq!(overlay(&draw(pointer(outside, None))), (false, false));
    }
}

#[test]
fn minimap_fades_only_the_background_and_settles_after_leaving() {
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut docs = session(&"body\n".repeat(300));
    let doc = docs.active_mut().unwrap();
    let mut reader = Reader {
        animate_overlays: true,
        ..Default::default()
    };
    let mut draw = |events| window.run(events, |ui| reader.show(ui, Language::English, doc, 14));
    let idle = draw(vec![]);
    let map = find(&idle.widgets, "Minimap").rect;
    let accent = app_design::theme::syntax::Syntax::of(window.context()).active_number;
    let alpha = |out: &Output, width| {
        out.shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Rect(r) if r.rect.left() == map.left() && r.rect.width() == width && r.fill.a() < 255 => {
                    Some(r.fill.a())
                }
                _ => None,
            })
            .max()
            .unwrap_or(0)
    };
    let full = accent.gamma_multiply(0.18).a();
    let pressed = draw(pointer(map.center(), Some(true)));
    assert!((1..full).contains(&alpha(&pressed, map.width())));
    assert_eq!(alpha(&pressed, 2.), accent.gamma_multiply(0.65).a());
    let released = draw(pointer(map.center(), Some(false)));
    assert_eq!(alpha(&released, 2.), 0);
    for _ in 0..6 {
        draw(vec![]);
    }
    assert_eq!(alpha(&draw(vec![]), map.width()), full);
    let leaving = draw(pointer(window.screen().center(), None));
    assert!((1..full).contains(&alpha(&leaving, map.width())));
    for _ in 0..8 {
        draw(vec![]);
    }
    assert_eq!(alpha(&draw(vec![]), map.width()), 0);
}

#[test]
fn minimap_covers_long_lines_and_has_a_full_height_gradient_and_left_divider_even_for_short_files() {
    let mut docs = session(&"long_line ".repeat(120));
    let doc = docs.active_mut().unwrap();
    let mut reader = Reader::default();
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5)] {
        window.resize(size * scale, scale, 1.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            let out = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
            let code = find(&out.widgets, "Code editor").rect;
            let map = find(&out.widgets, "Minimap").rect;
            let column = map.with_max_y(code.bottom());
            assert_eq!(map.height(), 3.);
            assert_eq!(code.right(), map.left());
            let [right, left] = Palette::surface_gradient(theme);
            assert!(left.intensity() < right.intensity());
            let background = out
                .shapes
                .iter()
                .position(|s| {
                    matches!(&s.shape, egui::Shape::Mesh(m) if m.calc_bounds() == column && m.vertices.iter().all(|v|
                    v.color == if v.pos.x == column.left() { left } else { right }))
                })
                .unwrap();
            assert!(out.shapes[..background].iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("long_line") && s.clip_rect.right() <= code.right())
            }));
            let shadow = column.with_min_x(column.left() - 8.).with_max_x(column.left());
            assert!(
                !out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Mesh(m) if m.calc_bounds() == shadow))
            );
            let divider = out
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if points[0].x == points[1].x
                            && points[0].x < code.left() + 60.
                            && (points[0].y - points[1].y).abs() >= code.height() - 1. =>
                    {
                        Some(stroke.color)
                    }
                    _ => None,
                })
                .unwrap();
            let edge = column.with_max_x(column.left() + 1.);
            let gray = Palette::for_theme(theme).background.blend(divider);
            assert!(
                out.shapes[background + 1..]
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == edge && r.fill == gray))
            );
        }
    }
}

#[test]
fn sticky_headers_stay_inside_code_and_jump_without_moving_the_minimap() {
    let text = format!("# Project\n## Features\n### 编辑\n{}", "body\n".repeat(300));
    let mut docs = app_editor::Session::default();
    docs.open(
        "sample.md".into(),
        app_editor::Buffer::build([text.as_str()], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    doc.set_visible_lines(50..90);
    let mut analyzer = app_editor::syntax::Analyzer::default();
    assert!(doc.accept_analysis(analyzer.analyze(doc.syntax_request().unwrap(), || false).unwrap()));
    let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        window.set_theme(theme);
        doc.set_view(app_editor::persistence::View {
            offset: [0., 1100.],
            ..Default::default()
        });
        let mut reader = Reader::default();
        let mut draw = |window: &Window, events, hidden| {
            reader.sticky_scroll_hidden = hidden;
            window.run(events, |ui| reader.show(ui, Language::English, doc, 14))
        };
        for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
            window.resize(size, 1., 1.);
            let frame = draw(&window, vec![], false);
            let widgets = frame.widgets;
            let area = find(&widgets, "Code editor").rect;
            let map = find(&widgets, "Minimap").rect;
            let parent = find(&widgets, "Go to ## Features").rect;
            let child = find(&widgets, "Go to ### 编辑").rect;
            assert_eq!(parent.top(), area.top());
            assert_eq!(parent.bottom(), child.top());
            let block = parent.union(child);
            let top = Palette::surface_gradient(theme)[0];
            let bottom = app_design::theme::syntax::Syntax::of(window.context()).trail;
            assert!(frame.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Mesh(m) if m.calc_bounds() == block && m.vertices.iter().all(|v|
                    v.color == if v.pos.y == block.top() { top } else { bottom }))
            }));
            assert!(frame.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Mesh(m) if m.calc_bounds().left_top() == block.left_bottom()
                    && m.calc_bounds().right() == block.right() && m.vertices.iter().any(|v| v.color.a() == 0))
            }));
            assert!(child.right() <= map.left());
            assert_eq!(map.top(), area.top());
            assert_eq!(widgets.iter().filter(|w| w.text.starts_with("Go to ")).count(), 2);
            let off = draw(&window, vec![], true).widgets;
            assert_eq!(find(&off, "Minimap").rect, map);
            assert!(!off.iter().any(|w| w.text.starts_with("Go to ")));
        }
        let widgets = draw(&window, vec![], false).widgets;
        let pos = find(&widgets, "Go to ### 编辑").rect.center();
        draw(&window, pointer(pos, Some(true)), false);
        draw(&window, pointer(pos, Some(false)), false);
        let top = draw(&window, vec![], false).widgets;
        assert!(!top.iter().any(|w| w.text.starts_with("Go to ")));
        assert_eq!(doc.view().caret, doc.line_to_char(2).unwrap());
        assert!(window.context().memory(|m| m.has_focus(reader.id.unwrap())));
    }
}

#[test]
fn whitespace_marks_boundaries_and_tints_only_leading_columns() {
    let mut docs = session("  a b  c \n      d\n\tq\n");
    let doc = docs.active_mut().unwrap();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let window = Window::new(crate::MIN_SIZE * 2., 2., 1.);
        window.set_theme(theme);
        let mut reader = Reader::default();
        let frame = window.run(vec![], |ui| reader.show(ui, Language::English, doc, 14));
        let colors = app_design::theme::syntax::Syntax::of(window.context());
        let mut bands = Vec::new();
        let mut dots = Vec::new();
        for item in &frame.shapes {
            match &item.shape {
                egui::Shape::Rect(r) if [colors.indent_fill(0), colors.indent_fill(1)].contains(&r.fill) => {
                    bands.push((r.rect, r.fill));
                }
                egui::Shape::Circle(c) if c.fill == colors.whitespace() => dots.push(c.center),
                _ => {}
            }
        }
        assert_eq!(bands.len(), 4);
        assert_eq!(dots.len(), 12);
        assert!(bands[0].0.contains(dots[0]) && bands[0].0.contains(dots[1]));
        assert!(dots[2].x > bands[0].0.right() + bands[0].0.width());
        assert_eq!(bands[1].1, colors.indent_fill(0));
        assert_eq!(bands[2].1, colors.indent_fill(1));
        assert_eq!(bands[1].0.right(), bands[2].0.left());
        assert_eq!(bands[1].0.x_range(), bands[3].0.x_range());
        assert!((bands[1].0.width() - 2. * bands[0].0.width()).abs() < 0.01);
        assert!((bands[2].0.width() - bands[0].0.width()).abs() < 0.01);
    }
}

#[test]
fn active_pair_guide_bridges_empty_rows_and_follows_the_caret() {
    let source = "function view() {\n  return (\n    <div>\n\n    </div>\n  );\n}";
    let mut docs = app_editor::Session::default();
    docs.open(
        "view.tsx".into(),
        app_editor::Buffer::build([source], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    doc.set_visible_lines(0..7);
    let result = app_editor::syntax::Analyzer::default()
        .analyze(doc.syntax_request().unwrap(), || false)
        .unwrap();
    assert!(doc.accept_analysis(result));
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let colors = app_design::theme::syntax::Syntax::of(window.context());
    let draw = |line, focus| {
        window.run(vec![], |ui| {
            let layout = Layout::new(ui, doc, 14, false);
            let caret = doc.line_to_char(line).unwrap();
            layout.paint(
                ui,
                doc,
                egui::Pos2::ZERO,
                window.screen(),
                renderer::Highlight {
                    caret,
                    range: caret..caret,
                    active_match: false,
                    copy_progress: None,
                },
                focus,
            );
        })
    };
    let guides = |out: &Output, level| {
        out.shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == colors.active_guide(level) => {
                    Some(*points)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let inner = guides(&draw(3, true), 1);
    assert_eq!(inner.len(), 2);
    assert_eq!(inner[0][0], inner[1][0]);
    assert!(inner[0][1].x > inner[0][0].x);
    assert!(inner[1][1].y > inner[1][0].y);
    assert!(guides(&draw(3, false), 1).is_empty());
    let outer = guides(&draw(1, true), 0);
    assert_eq!(outer.len(), 2);
    assert!(outer[1][0].x < inner[1][0].x);
}

#[test]
fn copy_wave_moves_down_the_selection_and_stops() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        window.set_theme(theme);
        let mut docs = session("one\ntwo\nthree");
        let doc = docs.active_mut().unwrap();
        let mut reader = Reader {
            focus: true,
            minimap_hidden: true,
            ..Default::default()
        };
        let mut draw = |time, events, animate| {
            reader.animate_overlays = animate;
            let frame = window.run_at(time, events, |ui| reader.show(ui, Language::English, doc, 14));
            let base = app_design::theme::syntax::Syntax::of(window.context()).selection;
            let peak = base.lerp_to_gamma(app_design::theme::Accent::of(window.context()), 0.24);
            frame.shapes.iter().find_map(|item| match &item.shape {
                egui::Shape::Rect(r) if r.fill == peak => Some(r.rect.center().y),
                _ => None,
            })
        };
        draw(0., vec![], true);
        draw(0.1, modified(Key::A, PRIMARY_MODIFIER), true);
        draw(0.2, modified(Key::C, PRIMARY_MODIFIER), true);
        let first = draw(0.266, vec![], true).unwrap();
        let middle = draw(0.371, vec![], true).unwrap();
        let last = draw(0.434, vec![], true).unwrap();
        assert!(first < middle && middle < last);
        assert_eq!(draw(0.51, vec![], true), None);
        draw(0.7, vec![egui::Event::Copy], true);
        assert_eq!(draw(0.766, vec![], true), Some(first));
        draw(0.8, press(Key::ArrowLeft), true);
        assert_eq!(draw(0.871, vec![], true), None);
        draw(1., modified(Key::A, PRIMARY_MODIFIER), false);
        draw(1.1, vec![egui::Event::Copy], false);
        assert_eq!(draw(1.166, vec![], false), None);
        assert_eq!(reader.selection.range(), 0..doc.char_count());
    }
}

#[test]
fn copy_reuses_visible_fills_and_returns_to_idle_for_one_line_and_large_files() {
    for (lines, duration) in [(1, 0.23), (100_000, 0.30)] {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut docs = session(&"abc\n".repeat(lines));
        let doc = docs.active_mut().unwrap();
        let mut reader = Reader {
            focus: true,
            minimap_hidden: true,
            animate_overlays: true,
            ..Default::default()
        };
        let mut draw = |time, events| {
            let frame = window.run_at(time, events, |ui| reader.show(ui, Language::English, doc, 14));
            let rects = frame
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Rect(r) => Some((r.rect, r.fill)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            (rects, frame.repaint_delay)
        };
        draw(0., vec![]);
        draw(0.1, modified(Key::A, PRIMARY_MODIFIER));
        let (base, _) = draw(0.2, vec![]);
        draw(1., vec![egui::Event::Copy]);
        let (active, _) = draw(1. + duration / 2., vec![]);
        assert!(base.len() < 200);
        assert_ne!(active, base);
        assert!(active.iter().map(|r| r.0).eq(base.iter().map(|r| r.0)));
        assert_eq!(draw(1. + duration + 0.001, vec![]).0, base);
        for i in 1..=4 {
            draw(1. + duration + i as f64 * 0.01, vec![]);
        }
        assert_eq!(draw(1. + duration + 0.05, vec![]).1, Duration::MAX);
    }
}
