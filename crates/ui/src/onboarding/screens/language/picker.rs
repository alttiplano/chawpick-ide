use super::flags;

use app_i18n::{Language, Text};
use eframe::egui::emath::GuiRounding;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Color32, CursorIcon, Event, FocusDirection, FontId, Key, Mesh, Modifiers, MouseWheelUnit, Pos2, Rect, Response,
    Role, Sense, Shape, Stroke, Ui, WidgetInfo, lerp, pos2, vec2,
};

use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::motion::MotionPreference;
use app_window::frame;

#[derive(Default)]
pub(in crate::onboarding) struct Picker {
    pub selected: Option<Language>,
    transition: Option<(f64, i32)>,
    scroll: f32,
    focused: bool,
    // Pointer input dims the focused lines until the keyboard is used again.
    keyboard: bool,
}

fn offset(language: Language, steps: i32) -> Language {
    let languages = Language::ALL;
    let Some(index) = languages.iter().position(|&l| l == language) else {
        return language;
    };
    languages[(index as i32 + steps).rem_euclid(languages.len() as i32) as usize]
}

fn pointer_step(rect: Rect, pos: Pos2) -> i32 {
    let dy = pos.y - rect.center().y;
    if pos.x <= rect.right() - style::PICKER_ARROW_WIDTH && dy.abs() <= rect.height() / 6.0 {
        return 0;
    }
    if dy < 0.0 { -1 } else { 1 }
}

impl Picker {
    /// Returns the shown language and the wheel's response.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        palette: &Palette,
        initial: Language,
        motion: MotionPreference,
    ) -> (Language, Response) {
        let mut response = ui.allocate_rect(rect, Sense::click());
        let now = ui.input(|input| input.time);
        let step = self.step(ui, &response);
        let focused = response.has_focus();
        if focused && !self.focused {
            // Tab, the arrow keys and assistive technology brighten the lines; a click does not.
            self.keyboard = !response.clicked();
        }
        self.focused = focused;
        let selected = offset(initial, step);
        if step != 0 {
            self.selected = Some(selected);
            self.transition = Some((now, step));
            response.mark_changed();
        }
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(
                Role::SpinButton,
                ui.is_enabled(),
                selected.text(Text::ChooseYourLanguage),
            );
            info.current_text_value = Some(selected.text(Text::LanguageName).to_owned());
            info
        });

        if !frame::is_visible(ui) || !ui.is_rect_visible(rect) {
            return (selected, response);
        }
        let mut shift = 0.0;
        if let Some((start, direction)) = self.transition {
            let remaining = 1.0 - (now - start) / style::PICKER_SECONDS;
            if motion == MotionPreference::Normal && remaining > 0.0 {
                shift = direction as f32 * (remaining * remaining) as f32;
                ui.ctx().request_repaint();
            } else {
                self.transition = None;
            }
        }
        draw(ui, &response, palette, selected, shift, focused && self.keyboard);
        (selected, response)
    }

    fn step(&mut self, ui: &Ui, response: &Response) -> i32 {
        if response.gained_focus() {
            response.scroll_to_me_animation(None, ScrollAnimation::none());
        }
        if response.has_focus() || ui.memory(|m| m.focused().is_none()) {
            let step = ui.input_mut(|i| {
                i32::from(i.consume_key(Modifiers::NONE, Key::ArrowDown))
                    - i32::from(i.consume_key(Modifiers::NONE, Key::ArrowUp))
            });
            if step != 0 {
                self.keyboard = true;
                // egui queues directional focus before the widget can consume the key.
                ui.memory_mut(|m| m.move_focus(FocusDirection::None));
                if !response.has_focus() {
                    response.request_focus();
                }
                return step;
            }
        }
        let rect = response.rect;
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            self.keyboard = false;
            response.request_focus();
            let step = pointer_step(rect, p);
            if step != 0 {
                return step;
            }
        }
        if !response.hovered() || ui.clip_rect().height() < rect.height() {
            self.scroll = 0.0;
            return 0;
        }
        // Use raw wheel events so egui's smoothing tail never advances extra rows.
        let step = ui.input_mut(|input| {
            if !input.modifiers.is_none() {
                return 0;
            }
            input.smooth_scroll_delta.y = 0.0;
            for event in &input.events {
                if let Event::MouseWheel { unit, delta, .. } = event {
                    self.scroll -= match unit {
                        MouseWheelUnit::Point => delta.y / style::PICKER_ROW,
                        _ => delta.y,
                    };
                }
            }
            let step = self.scroll.trunc() as i32;
            self.scroll = self.scroll.fract();
            step.signum()
        });
        if step != 0 {
            self.keyboard = false;
        }
        step
    }
}

// ----------------------------- MARK: Wheel

fn draw(ui: &Ui, response: &Response, palette: &Palette, selected: Language, shift: f32, keyboard_focus: bool) {
    let rect = response.rect;
    let row = rect.height() / 3.0;
    let center = rect.center();
    let painter = ui.painter_at(rect);
    let arrow = style::PICKER_ARROW_WIDTH;
    let inset = arrow.min((rect.width() - 108.0).max(0.0) / 2.0);
    let selection = rect.shrink2(vec2(inset, row));
    painter.add(band(selection, palette.base.control_hover, style::PICKER_BAND_FADE));
    // One-pixel lines border the band from inside. A longer fade than the band's keeps them
    // fine and shows no corners. Keyboard focus brightens them.
    let ppp = ui.pixels_per_point();
    let pixel = 1.0 / ppp;
    let opacity = if keyboard_focus {
        style::PICKER_LINE_FOCUS_OPACITY
    } else {
        style::PICKER_LINE_OPACITY
    };
    let (top, bottom) = (
        selection.top().round_to_pixels(ppp),
        selection.bottom().round_to_pixels(ppp),
    );
    for edge in [top..=top + pixel, bottom - pixel..=bottom] {
        let line = Rect::from_x_y_ranges(selection.x_range(), edge);
        painter.add(band(
            line,
            palette.base.foreground.gamma_multiply(opacity),
            style::PICKER_LINE_FADE,
        ));
    }

    for index in -2..=2 {
        let distance = index as f32 + shift;
        if distance.abs() >= 2.0 {
            continue;
        }
        let weight = 1.0 - distance.abs().min(1.0);
        let language = offset(selected, index);
        let size = (style::PICKER_TEXT + weight * (style::PICKER_SELECTED_TEXT - style::PICKER_TEXT))
            .min(row * 0.65)
            .min(rect.width() / 8.0)
            .round();
        let (color, flag_opacity) = row_look(palette, distance);
        let text = painter.layout_no_wrap(
            language.text(Text::LanguageName).to_owned(),
            FontId::proportional(size),
            color,
        );
        let y = center.y + distance * row;
        let flag_width = size * 1.12;
        let x = center.x - (text.size().x + flag_width + 8.0) / 2.0;
        let flag = Rect::from_center_size(pos2(x + flag_width / 2.0, y), vec2(flag_width, flag_width * 0.66));
        flags::paint(&painter, flag, language, flag_opacity);
        painter.galley(pos2(flag.right() + 8.0, y - text.size().y / 2.0), text, color);
    }

    let pointer = response.hover_pos();
    if pointer.is_some_and(|pos| pointer_step(rect, pos) != 0) {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    for direction in [-1.0, 1.0] {
        let x = rect.right() - arrow.min(rect.width() * 0.18) / 2.0;
        let y = center.y + direction * row * 0.4;
        let hovered = pointer.is_some_and(|p| p.x > rect.right() - arrow && (p.y - center.y) * direction > 0.0);
        let color = if hovered {
            palette.base.foreground
        } else {
            palette.base.muted
        };
        painter.add(Shape::line(
            vec![pos2(x - 4.5, y), pos2(x, y + 4.0 * direction), pos2(x + 4.5, y)],
            Stroke::new(1.5, color),
        ));
    }
}

/// Text color and flag opacity for a row `distance` rows away from the selection.
fn row_look(palette: &Palette, distance: f32) -> (Color32, f32) {
    let near = distance.abs().min(1.0);
    // Rows beyond the neighbors keep fading.
    let far = lerp(1.0..=style::PICKER_FAR_OPACITY, (distance.abs() - 1.0).clamp(0.0, 1.0));
    let text = palette
        .base
        .foreground
        .lerp_to_gamma(palette.faded, near)
        .gamma_multiply(far);
    (text, lerp(1.0..=style::PICKER_FLAG_OPACITY, near) * far)
}

/// Solid in the middle and fading out over `share` of the width on each side instead of showing corners.
fn band(rect: Rect, color: Color32, share: f32) -> Mesh {
    const STEPS: usize = 8;
    let fade = rect.width() * share;
    let ramp = (0..=STEPS).map(|step| step as f32 / STEPS as f32);
    let left = ramp.clone().map(|t| (rect.left() + t * fade, t));
    let right = ramp.rev().map(|t| (rect.right() - t * fade, t));

    let mut mesh = Mesh::default();
    let columns = 2 * (STEPS + 1);
    mesh.reserve_vertices(2 * columns);
    mesh.reserve_triangles(2 * (columns - 1));
    for (x, t) in left.chain(right) {
        // Ease the ramp so neither end shows a visible edge.
        let shade = color.gamma_multiply(t * t * (3.0 - 2.0 * t));
        mesh.colored_vertex(pos2(x, rect.top()), shade);
        mesh.colored_vertex(pos2(x, rect.bottom()), shade);
    }
    for column in 0..mesh.vertices.len() as u32 / 2 - 1 {
        let (top, bottom) = (2 * column, 2 * column + 1);
        mesh.add_triangle(top, bottom, top + 2);
        mesh.add_triangle(bottom, top + 2, bottom + 2);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, press};
    use eframe::egui::{self, MouseWheelSource, PointerButton, Theme, TouchPhase};

    #[test]
    fn rows_fade_with_their_distance_from_the_selection() {
        for mode in [Theme::Dark, Theme::Light] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            let palette = Palette::of(&ctx);
            assert_eq!(row_look(palette, 0.0), (palette.base.foreground, 1.0));
            for side in [-1.0, 1.0] {
                assert_eq!(row_look(palette, side), (palette.faded, style::PICKER_FLAG_OPACITY));
            }
            let flags: Vec<f32> = (0..20).map(|step| row_look(palette, step as f32 / 10.0).1).collect();
            assert!(flags.windows(2).all(|pair| pair[1] < pair[0]), "{mode:?}: {flags:?}");
            // Two rows out, both the text and the flag reach the far opacity.
            let (text, flag) = row_look(palette, 1.99);
            let far = style::PICKER_FAR_OPACITY;
            assert!((f32::from(text.a()) / 255.0 - far).abs() < 0.02, "{mode:?}: {text:?}");
            assert!(
                (flag - style::PICKER_FLAG_OPACITY * far).abs() < 0.01,
                "{mode:?}: {flag}"
            );
        }
    }

    #[test]
    fn the_band_and_its_lines_fade_out_at_both_sides_and_stay_solid_between() {
        let rect = Rect::from_min_max(pos2(10.0, 0.0), pos2(310.0, 42.0));
        let color = Color32::from_rgba_unmultiplied(255, 255, 255, 20);
        for share in [style::PICKER_BAND_FADE, style::PICKER_LINE_FADE] {
            let mesh = band(rect, color, share);
            assert!(mesh.is_valid());
            assert_eq!(mesh.calc_bounds(), rect);

            let fade = rect.width() * share;
            for vertex in &mesh.vertices {
                let x = vertex.pos.x;
                if x == rect.left() || x == rect.right() {
                    assert_eq!(vertex.color, Color32::TRANSPARENT, "{share}: {x}");
                }
                if (rect.left() + fade..=rect.right() - fade).contains(&x) {
                    assert_eq!(vertex.color, color, "{share}: {x}");
                }
            }
            // One shade per column, rising from the left side and falling toward the right.
            let shades: Vec<u8> = mesh.vertices.iter().step_by(2).map(|vertex| vertex.color.a()).collect();
            let (rising, falling) = shades.split_at(shades.len() / 2);
            assert!(rising.windows(2).all(|pair| pair[0] <= pair[1]), "{share}: {shades:?}");
            assert!(falling.windows(2).all(|pair| pair[0] >= pair[1]), "{share}: {shades:?}");
        }
    }

    #[test]
    fn keyboard_focus_brightens_the_one_pixel_lines_around_the_selection() {
        for (mode, scale) in [
            (Theme::Dark, 1.0),
            (Theme::Light, 1.0),
            (Theme::Dark, 1.25),
            (Theme::Light, 2.0),
        ] {
            let window = Window::new(vec2(640.0, 400.0) * scale, scale, 1.0);
            window.set_theme(mode);
            let mut picker = Picker::default();
            let rect = Rect::from_center_size(window.screen().center(), vec2(360.0, 126.0));
            // Counts the lines brightened by keyboard focus, after checking both are drawn one pixel thick.
            let mut lines = |events| {
                let mut color = Color32::TRANSPARENT;
                let output = window.run(events, |ui| {
                    let initial = picker.selected.unwrap_or(Language::English);
                    let palette = Palette::of(ui.ctx());
                    color = palette.base.foreground.gamma_multiply(style::PICKER_LINE_FOCUS_OPACITY);
                    picker.show(ui, rect, palette, initial, MotionPreference::Reduced);
                });
                let thin = |mesh: &Mesh| (mesh.calc_bounds().height() * scale - 1.0).abs() < 1e-3;
                let lit = |mesh: &Mesh| mesh.vertices.iter().any(|vertex| vertex.color == color);
                let lines: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        Shape::Mesh(mesh) if thin(mesh) => Some(mesh),
                        _ => None,
                    })
                    .collect();
                assert_eq!(lines.len(), 2, "{mode:?} at {scale}");
                lines.into_iter().filter(|mesh| lit(mesh)).count()
            };
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let top_row = rect.center() - vec2(0.0, 42.0);
            let outside = rect.left_top() - vec2(20.0, 20.0);
            let wheel = Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, -1.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            };
            let steps = [
                (Vec::new(), 0),
                (press(Key::Tab), 2),
                (Vec::new(), 2),
                (vec![Event::PointerMoved(top_row), button(top_row, true)], 2),
                (vec![button(top_row, false)], 0),
                (Vec::new(), 0),
                (press(Key::ArrowDown), 2),
                (vec![Event::PointerMoved(rect.center()), wheel], 0),
                (press(Key::ArrowUp), 2),
                (vec![Event::PointerMoved(outside), button(outside, true)], 2),
                (vec![button(outside, false)], 0),
                // Arrows without any focus still reach the wheel, and the ring returns.
                (press(Key::ArrowDown), 2),
            ];
            for (step, (events, expected)) in steps.into_iter().enumerate() {
                assert_eq!(lines(events), expected, "{mode:?} at {scale}, step {step}");
            }
        }
    }

    #[test]
    fn a_covered_wheel_keeps_the_selection_without_animating() {
        let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
        let mut picker = Picker::default();
        let mut run = |time, events| {
            window.run_at(time, events, |ui| {
                let initial = picker.selected.unwrap_or(Language::English);
                picker.show(
                    ui,
                    ui.max_rect(),
                    Palette::of(ui.ctx()),
                    initial,
                    MotionPreference::Normal,
                );
            })
        };
        run(0.0, Vec::new());
        run(0.1, press(Key::ArrowDown));
        window.set_occluded(true);
        run(0.11, Vec::new());
        let hidden = run(0.12, Vec::new());
        assert!(hidden.shapes.is_empty());
        assert_eq!(hidden.repaint_delay, std::time::Duration::MAX);
        window.set_occluded(false);
        assert!(!run(1.0, Vec::new()).shapes.is_empty());
        assert_eq!(picker.selected, Some(Language::Spanish));
        assert!(picker.transition.is_none());
    }

    #[test]
    fn arrows_wrap_and_stop_repainting_after_the_transition() {
        for motion in [
            MotionPreference::Normal,
            MotionPreference::Pending,
            MotionPreference::Reduced,
        ] {
            let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
            let mut picker = Picker::default();
            let mut run = |time, events| {
                let mut selected = Language::English;
                let output = window.run_at(time, events, |ui| {
                    let initial = picker.selected.unwrap_or(Language::English);
                    selected = picker.show(ui, ui.max_rect(), Palette::of(ui.ctx()), initial, motion).0;
                });
                (selected, picker.transition.is_some(), output.repaint_delay)
            };
            run(0.0, vec![]);
            for (i, (key, expected)) in [
                (Key::ArrowDown, Language::Spanish),
                (Key::ArrowDown, Language::SimplifiedChinese),
                (Key::ArrowDown, Language::English),
                (Key::ArrowUp, Language::SimplifiedChinese),
            ]
            .into_iter()
            .enumerate()
            {
                let (language, moving, _) = run((i + 1) as f64 * 0.1, press(key));
                assert_eq!(language, expected);
                assert_eq!(moving, motion == MotionPreference::Normal);
            }
            run(1.0, vec![]);
            run(1.1, vec![]);
            assert_eq!(run(1.2, vec![]).2, std::time::Duration::MAX);
        }
    }

    #[test]
    fn only_rows_and_arrows_that_change_the_language_show_a_hand() {
        let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
        let mut picker = Picker::default();
        let rect = Rect::from_center_size(window.screen().center(), vec2(360.0, 126.0));
        let mut frame = |events| {
            window.run(events, |ui| {
                picker.show(
                    ui,
                    rect,
                    Palette::of(ui.ctx()),
                    Language::English,
                    MotionPreference::Reduced,
                );
            })
        };
        frame(Vec::new());
        for (pos, cursor) in [
            (rect.center() - vec2(0.0, 42.0), CursorIcon::PointingHand),
            (rect.center(), CursorIcon::Default),
            (rect.center() + vec2(0.0, 42.0), CursorIcon::PointingHand),
            (rect.right_center() + vec2(-16.0, -16.0), CursorIcon::PointingHand),
            (rect.right_center() + vec2(-16.0, 16.0), CursorIcon::PointingHand),
            (rect.right_center() + vec2(20.0, 0.0), CursorIcon::Default),
        ] {
            assert_eq!(frame(vec![Event::PointerMoved(pos)]).cursor, cursor, "{pos:?}");
        }
        assert_eq!(picker.selected, None);
    }

    #[test]
    fn wheel_row_and_chevron_select_one_step_each() {
        let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
        let mut picker = Picker::default();
        let rect = Rect::from_center_size(window.screen().center(), vec2(360.0, 126.0));
        let mut run = |events| {
            window.frame(events, |ui| {
                let initial = picker.selected.unwrap_or(Language::English);
                picker.show(ui, rect, Palette::of(ui.ctx()), initial, MotionPreference::Reduced);
            });
            picker.selected
        };
        run(vec![]);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, -1.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(run(vec![Event::PointerMoved(egui::Pos2::ZERO), wheel.clone()]), None);
        assert_eq!(
            run(vec![Event::PointerMoved(rect.center()), wheel]),
            Some(Language::Spanish)
        );
        for (pos, expected) in [
            (rect.center() - vec2(0.0, 42.0), Language::English),
            (rect.right_center() + vec2(-16.0, 16.0), Language::Spanish),
        ] {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(vec![Event::PointerMoved(pos), button(true)]);
            assert_eq!(run(vec![button(false)]), Some(expected));
        }
    }
}
