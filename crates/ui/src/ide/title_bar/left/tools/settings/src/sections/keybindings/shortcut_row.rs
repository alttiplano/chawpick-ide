use super::recorder::Rejection;
use crate::components::icon;
use app_design::motion::MotionPreference;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{Binding, Shortcut, ShortcutIssue};
use egui::{Align2, FontId, Rect, Role, Sense, Shape, StrokeKind, Ui, WidgetInfo, epaint, vec2};

pub(super) struct Capture<'a> {
    pub customized: bool,
    pub rejected: Option<&'a Rejection>,
    pub motion: MotionPreference,
}

const BACKSPACE_WIDTH: f32 = 354.;

fn message(issue: ShortcutIssue) -> (Text, Text) {
    match issue {
        ShortcutIssue::System => (Text::ShortcutReservedSystem, Text::ShortcutReservedSystemShort),
        ShortcutIssue::Ide => (Text::ShortcutReservedIde, Text::ShortcutReservedIdeShort),
        ShortcutIssue::Unsupported => (Text::ShortcutUnsupported, Text::ShortcutUnsupportedShort),
    }
}

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    label: Text,
    title: &str,
    value: Option<Shortcut>,
    binding: Binding,
    capture: Option<Capture<'_>>,
) -> (egui::Response, bool, bool) {
    let recording = capture.is_some();
    let rejected = capture.as_ref().and_then(|c| c.rejected);
    let issue = if recording {
        rejected.map(|r| r.issue)
    } else {
        value.and_then(Shortcut::issue)
    };
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let shortcut_width = if value.is_some_and(|k| k.key == Shortcut::BACKSPACE) {
        BACKSPACE_WIDTH
    } else if value.is_some_and(|k| k.ctrl && k.alt && k.shift) {
        288.
    } else {
        220.
    };
    let narrow = ui.available_width() < 240. + shortcut_width;
    let (rect, button) = ui.allocate_exact_size(
        vec2(ui.available_width(), if narrow { 68. } else { 48. }),
        Sense::click(),
    );
    let painter = ui.painter();
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    let warning_color = if let Some(reason) = issue {
        warning(ui, &button, lang.text(message(reason).0), capture.as_ref())
    } else {
        p.danger
    };
    if recording || button.hovered() {
        painter.rect_filled(rect, 6, p.control_hover);
    }
    if recording {
        let mut outline = Vec::new();
        epaint::tessellator::path::rounded_rectangle(&mut outline, epaint::RoundedRect::new(rect.shrink(0.5), 5.5));
        outline.push(outline[0]);
        let border = if rejected.is_some() {
            p.background.lerp_to_gamma(warning_color, 0.48)
        } else {
            accent
        };
        painter.extend(Shape::dashed_line(&outline, (1., border), 3., 3.));
    } else if button.has_focus() {
        painter.rect_stroke(rect, 6, (1., accent), StrokeKind::Inside);
    }
    let start = rect.left_center() + vec2(16., if narrow { -15. } else { 0. });
    if issue.is_some() {
        painter.text(
            start,
            Align2::CENTER_CENTER,
            "⚠",
            FontId::proportional(16.),
            warning_color,
        );
    } else if matches!(label, Text::ToggleLeft | Text::ToggleBottom | Text::ToggleRight) {
        icon(painter, start, label, p.muted.lerp_to_gamma(p.foreground, 0.48), 16.);
    } else {
        icon(painter, start, label, p.muted, 18.);
    }
    let pen = rect.right_center() + vec2(-19., if narrow { 14. } else { 0. });
    let mut clear = false;
    let mut reset = false;
    if recording {
        let hit = Rect::from_center_size(pen, vec2(30., 30.));
        let remove = ui
            .interact(hit, button.id.with("clear"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        remove.widget_info(|| WidgetInfo::labeled(Role::Button, true, lang.text(Text::ClearSlot)));
        crate::components::paint_close_icon(painter, pen, p.foreground);
        clear = remove.clicked();
    } else {
        let gray = p.muted.gamma_multiply(if ui.visuals().dark_mode { 0.72 } else { 0.80 });
        let ink = if button.hovered() {
            accent
        } else {
            gray.gamma_multiply(0.8)
        };
        app_design::components::paint_pencil_icon(painter, pen, ink);
    }
    let mut end = pen - vec2(23., 0.);
    if capture.as_ref().is_some_and(|c| c.customized) {
        let label = lang.text(Text::ResetShortcut);
        let font = FontId::proportional(13.);
        let text = painter.layout_no_wrap(label.into(), font, p.foreground);
        let hit = Rect::from_center_size(end - vec2(text.size().x / 2. + 6., 0.), vec2(text.size().x + 12., 30.));
        let restore = ui
            .interact(hit, button.id.with("restore"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        restore.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        if restore.hovered() || restore.has_focus() {
            painter.rect_stroke(hit, 5, (1., accent), StrokeKind::Inside);
        }
        painter.galley(hit.center() - text.size() / 2., text, p.foreground);
        reset = restore.clicked();
        end.x = hit.left() - 10.;
    }
    let preview = if let Some(r) = rejected {
        Some((r.label.clone(), warning_color, p.danger_colors(false).1))
    } else if recording {
        let pending = ui.input(|i| egui::ModifierNames::NAMES.format(&i.modifiers, cfg!(target_os = "macos")));
        (!pending.is_empty()).then_some((pending, p.muted, p.control_hover))
    } else {
        None
    };
    let has_preview = preview.is_some();
    if let Some((label, ink, fill)) = preview {
        let font = FontId::monospace(13.5);
        let text = painter.layout_no_wrap(label, font, ink);
        let width = (text.size().x + 14.).min((end.x - rect.left() - 8.).max(0.));
        let cap = Rect::from_center_size(end - vec2(width / 2., 0.), vec2(width, 26.));
        painter.rect_filled(cap, 5, fill);
        painter.with_clip_rect(cap).galley(
            Align2::CENTER_CENTER.anchor_size(cap.center(), text.size()).min,
            text,
            ink,
        );
        end.x -= width;
    } else if recording || value.is_none() {
        painter.text(
            end,
            Align2::RIGHT_CENTER,
            if recording { "…" } else { lang.text(Text::Unassigned) },
            FontId::proportional(14.),
            p.muted,
        );
    } else if let Some(key) = value {
        paint_keycaps(ui, key, end, binding.is_global() && issue.is_none(), &button, lang);
    }
    // Keep the original row geometry even if the preview has more modifiers.
    let title_start = start + vec2(20., 0.);
    let title_end = if narrow {
        rect.right() - 8.
    } else if has_preview {
        end.x - 8.
    } else {
        rect.right() - shortcut_width
    };
    let available = (title_end - title_start.x).max(0.);
    let font = FontId::proportional(14.5);
    let (text, color) = if let Some(r) = rejected {
        let (long, short) = message(r.issue);
        let full = lang.text(long);
        let fits = painter
            .layout_no_wrap(full.into(), font.clone(), warning_color)
            .size()
            .x
            <= available;
        (if fits { full } else { lang.text(short) }, warning_color)
    } else {
        (title, p.foreground)
    };
    painter
        .with_clip_rect(rect.with_max_x(title_end))
        .text(title_start, Align2::LEFT_CENTER, text, font, color);
    (button.on_hover_cursor(egui::CursorIcon::PointingHand), clear, reset)
}

fn warning(ui: &Ui, button: &egui::Response, description: &str, capture: Option<&Capture<'_>>) -> egui::Color32 {
    let p = Palette::of(ui.ctx());
    let Some(Capture {
        rejected: Some(rejected),
        motion,
        ..
    }) = capture
    else {
        button.clone().on_hover_text(description);
        return p.danger;
    };
    ui.ctx().accesskit_node_builder(button.id, |node| {
        node.set_description(format!("{} · {description}", rejected.label));
    });
    if *motion != MotionPreference::Normal {
        return p.danger;
    }
    let t = ui.input(|i| ((i.time - rejected.since) / 0.12).clamp(0., 1.) as f32);
    if t < 1. {
        ui.ctx().request_repaint();
    }
    p.foreground.lerp_to_gamma(p.danger, t)
}

fn paint_keycaps(ui: &Ui, key: Shortcut, end: egui::Pos2, global: bool, button: &egui::Response, lang: Language) {
    let mut buf = [0; 4];
    let name = if key.key == Shortcut::BACKSPACE && button.rect.width() < BACKSPACE_WIDTH {
        "Bksp"
    } else {
        key.key_name(&mut buf)
    };
    let caps = paint_keys(ui, name, key.modifiers(), end);
    if !global {
        return;
    }
    let hint = lang.text(Text::GlobalShortcutHint);
    ui.ctx()
        .accesskit_node_builder(button.id, |node| node.set_description(hint));
    let bounds = caps.expand2(vec2(5., 3.));
    if ui.is_rect_visible(bounds) {
        global_corners(ui.painter(), bounds, Accent::of(ui.ctx()));
        if button.hovered() && ui.rect_contains_pointer(bounds) {
            button.clone().on_hover_text(hint);
        }
    }
}

fn global_corners(painter: &egui::Painter, rect: Rect, accent: egui::Color32) {
    for (corner, x, y) in [
        (rect.left_top(), 1., 1.),
        (rect.right_top(), -1., 1.),
        (rect.left_bottom(), 1., -1.),
        (rect.right_bottom(), -1., -1.),
    ] {
        let at = |u: f32, v: f32| corner + vec2(u * x, v * y);
        painter.add(Shape::line(
            vec![
                at(5.5, 0.),
                at(2.5, 0.),
                at(1.25, 0.33),
                at(0.33, 1.25),
                at(0., 2.5),
                at(0., 5.5),
            ],
            (1.5, accent),
        ));
    }
}

pub(super) fn paint_keys<'a>(
    ui: &Ui,
    key: &'a str,
    modifiers: impl DoubleEndedIterator<Item = &'a str>,
    mut end: egui::Pos2,
) -> Rect {
    let mut bounds = Rect::NOTHING;
    let painter = ui.painter();
    let p = Palette::of(ui.ctx());
    for (i, part) in std::iter::once(key).chain(modifiers.rev()).enumerate() {
        if i > 0 {
            painter.text(
                end - vec2(10., 0.),
                Align2::CENTER_CENTER,
                "+",
                FontId::proportional(14.),
                p.muted,
            );
            end.x -= 20.;
        }
        let width = if i == 0 {
            (part.chars().count() as f32 * 9. + 12.).max(30.)
        } else {
            48.
        };
        let cap = Rect::from_center_size(end - vec2(width / 2., 0.), vec2(width, 26.));
        painter.rect_filled(cap, 5, p.control_hover);
        painter.rect_stroke(cap, 5, (1., p.muted.gamma_multiply(0.42)), StrokeKind::Inside);
        painter.text(
            cap.center(),
            Align2::CENTER_CENTER,
            part,
            FontId::monospace(13.5),
            p.foreground,
        );
        bounds = bounds.union(cap);
        end.x -= width;
    }
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::Window;

    #[test]
    fn global_corners_follow_the_active_accent_and_wrap_only_assigned_keys() {
        use app_preferences::{Controls, ExplorerTab, Panel};
        use app_window::test_support::find;
        let mut window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let mode = Some(Controls::DEFAULT_TOGGLE_MODE);
        let menu = Some(Controls::DEFAULT_START_MENU);
        let reserved = Some(Shortcut {
            key: 'W',
            ..Controls::DEFAULT_TOGGLE_MODE
        });
        for (size, theme, width) in [
            (app_window::MIN_SIZE, egui::Theme::Light, 300.),
            (app_window::INITIAL_SIZE, egui::Theme::Dark, 760.),
        ] {
            window.resize(size, 1., 1.);
            window.set_theme(theme);
            for accent in Accent::ALL {
                accent.apply(window.context());
                for (binding, value, recording, marked) in [
                    (Binding::ToggleMode, mode, false, true),
                    (Binding::StartMenu, menu, false, true),
                    (Binding::GitReset, Some(Controls::DEFAULT_GIT_RESET), false, true),
                    (
                        Binding::Explorer(ExplorerTab::Files),
                        Controls::default_explorer()[0],
                        false,
                        true,
                    ),
                    (Binding::Wheel(2), menu, false, true),
                    (Binding::Panel(Panel::Bottom), mode, false, false),
                    (Binding::Wheel(2), None, false, false),
                    (Binding::ToggleMode, reserved, false, false),
                    (Binding::ToggleMode, mode, true, false),
                ] {
                    let lang = Language::English;
                    let title = lang.text(Text::ToggleMode);
                    let out = window.run(vec![], |ui| {
                        ui.set_width(width);
                        show(
                            ui,
                            lang,
                            Text::ToggleMode,
                            title,
                            value,
                            binding,
                            recording.then_some(Capture {
                                customized: false,
                                rejected: None,
                                motion: MotionPreference::Reduced,
                            }),
                        );
                    });
                    let row = find(&out.widgets, title);
                    let mut caps = Rect::NOTHING;
                    let mut corners = Rect::NOTHING;
                    let mut count = 0;
                    for item in &out.shapes {
                        match &item.shape {
                            Shape::Rect(r) if r.rect.height() == 26. => caps = caps.union(r.rect),
                            Shape::Path(path) if path.stroke.color == epaint::ColorMode::Solid(accent.color(theme)) => {
                                corners = corners.union(Rect::from_points(&path.points));
                                count += 1;
                            }
                            _ => {}
                        }
                    }
                    assert_eq!(count, if marked { 4 } else { 0 });
                    assert_eq!(
                        row.description.as_deref() == Some(lang.text(Text::GlobalShortcutHint)),
                        marked
                    );
                    if marked {
                        assert!(row.rect.contains_rect(corners));
                        assert_eq!(corners, caps.expand2(vec2(5., 3.)));
                    }
                }
            }
        }
    }

    #[test]
    fn pencil_uses_accent_on_hover_and_disappears_during_capture() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            let mut cursor = window.screen().center();
            for (hover, recording) in [(false, false), (true, false), (true, true)] {
                let output = window.run(vec![egui::Event::PointerMoved(cursor)], |ui| {
                    Accent::Orange.apply(ui.ctx());
                    let (row, _, _) = show(
                        ui,
                        Language::English,
                        Text::ToggleLeft,
                        Language::English.text(Text::ToggleLeft),
                        None,
                        Binding::Panel(app_preferences::Panel::Left),
                        recording.then_some(Capture {
                            customized: false,
                            rejected: None,
                            motion: MotionPreference::Reduced,
                        }),
                    );
                    cursor = row.rect.right_center() - vec2(19., 0.);
                });
                let fills: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        Shape::Path(path) if path.fill != egui::Color32::TRANSPARENT => Some(path.fill),
                        _ => None,
                    })
                    .collect();
                if recording {
                    assert!(fills.is_empty());
                } else {
                    assert_eq!(fills.len(), 2);
                    assert_eq!(fills[0], fills[1]);
                    let gray = Palette::for_theme(theme)
                        .muted
                        .gamma_multiply(if theme == egui::Theme::Dark { 0.72 } else { 0.80 });
                    assert_eq!(
                        fills[0],
                        if hover {
                            Accent::Orange.color(theme)
                        } else {
                            gray.gamma_multiply(0.8)
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn only_recording_rows_have_a_dashed_accent_outline() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            for recording in [false, true] {
                let output = window.run(vec![], |ui| {
                    Accent::Blue.apply(ui.ctx());
                    show(
                        ui,
                        Language::English,
                        Text::ToggleLeft,
                        Language::English.text(Text::ToggleLeft),
                        None,
                        Binding::Panel(app_preferences::Panel::Left),
                        recording.then_some(Capture {
                            customized: false,
                            rejected: None,
                            motion: MotionPreference::Reduced,
                        }),
                    );
                });
                let dashes = output
                    .shapes
                    .iter()
                    .filter(|item| {
                        matches!(&item.shape,
                            Shape::LineSegment { points, stroke } if stroke.color == Accent::Blue.color(theme)
                                && points[0].distance(points[1]) <= 3.1
                        )
                    })
                    .count();
                assert_eq!(dashes > 10, recording);
            }
        }
    }
}

#[cfg(test)]
mod warning_tests {
    use super::*;
    use app_window::test_support::{Window, find};

    #[test]
    fn warning_replaces_the_title_and_keeps_the_reset_and_clear_controls_still() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            window.set_theme(theme);
            let p = Palette::for_theme(theme);
            for lang in Language::ALL {
                for width in [300., 460., 780.] {
                    let title = lang.text(Text::ToggleLeft);
                    let draw = |rejected: Option<&Rejection>| {
                        window.run(vec![], |ui| {
                            ui.set_width(width);
                            show(
                                ui,
                                lang,
                                Text::ToggleLeft,
                                title,
                                None,
                                Binding::Panel(app_preferences::Panel::Left),
                                Some(Capture {
                                    customized: true,
                                    rejected,
                                    motion: MotionPreference::Reduced,
                                }),
                            );
                            show(
                                ui,
                                lang,
                                Text::ToggleBottom,
                                lang.text(Text::ToggleBottom),
                                None,
                                Binding::Panel(app_preferences::Panel::Bottom),
                                None,
                            );
                        })
                    };
                    let normal = draw(None);
                    for issue in [ShortcutIssue::Ide, ShortcutIssue::System, ShortcutIssue::Unsupported] {
                        let rejected = Rejection {
                            issue,
                            label: "Ctrl+Shift+Q".into(),
                            since: 0.,
                        };
                        let warning = draw(Some(&rejected));
                        for key in [
                            Text::ToggleLeft,
                            Text::ToggleBottom,
                            Text::ResetShortcut,
                            Text::ClearSlot,
                        ] {
                            let name = lang.text(key);
                            assert_eq!(find(&normal.widgets, name).rect, find(&warning.widgets, name).rect);
                        }
                        let (long, short) = message(issue);
                        let row = find(&warning.widgets, title);
                        assert!(row.description.as_ref().unwrap().contains(lang.text(long)));
                        let mut message_visible = false;
                        let mut keys_visible = false;
                        for item in &warning.shapes {
                            if let Shape::Text(t) = &item.shape {
                                let text = t.galley.text();
                                assert_ne!(text, title);
                                if text == lang.text(long) || text == lang.text(short) || text == rejected.label {
                                    assert!(
                                        item.clip_rect
                                            .expand(1.)
                                            .contains_rect(Rect::from_min_size(t.pos, t.galley.size())),
                                        "{lang:?} {width} {text}"
                                    );
                                    assert_eq!(t.fallback_color, p.danger);
                                    message_visible |= text != rejected.label;
                                    keys_visible |= text == rejected.label;
                                }
                            }
                        }
                        assert!(message_visible && keys_visible);
                    }
                }
            }
        }
    }

    #[test]
    fn mac_symbols_render_with_the_default_ui_and_code_fonts() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        window.context().set_os(egui::os::OperatingSystem::Mac);
        window.run(vec![], |ui| {
            app_design::theme::fonts::install(ui.ctx(), Default::default())
        });
        window.run(vec![], |ui| {
            ui.ctx().fonts_mut(|fonts| {
                for font in [FontId::monospace(13.5), FontId::proportional(14.)] {
                    assert!(fonts.has_glyphs(&font, "⌘⌥⇧⚠"));
                }
            })
        });
    }
}
