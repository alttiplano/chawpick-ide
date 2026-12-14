mod flags;

use app_i18n::{Language, Text};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Event, FocusDirection, FontId, Key, Modifiers, MouseWheelUnit, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use crate::theme::{self, MotionPreference, Palette};

#[derive(Default)]
pub struct Picker {
    pub selected: Option<Language>,
    transition: Option<(f64, i32)>,
    scroll: f32,
}

fn offset(language: Language, steps: i32) -> Language {
    let languages = Language::ALL;
    let index = languages.iter().position(|&l| l == language).unwrap() as i32;
    languages[(index + steps).rem_euclid(languages.len() as i32) as usize]
}

impl Picker {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        palette: &Palette,
        initial: Language,
        motion: MotionPreference,
    ) -> Language {
        let mut response = ui.allocate_rect(rect, Sense::click());
        let now = ui.input(|input| input.time);
        let step = self.step(ui, &response);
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

        let mut shift = 0.0;
        if let Some((start, direction)) = self.transition {
            let remaining = 1.0 - (now - start) / theme::PICKER_SECONDS;
            if motion == MotionPreference::Normal && remaining > 0.0 {
                shift = direction as f32 * (remaining * remaining) as f32;
                ui.ctx().request_repaint();
            } else {
                self.transition = None;
            }
        }
        draw(ui, &response, palette, selected, shift);
        selected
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
            response.request_focus();
            let dy = p.y - rect.center().y;
            if p.x > rect.right() - theme::PICKER_ARROW_WIDTH || dy.abs() > rect.height() / 6.0 {
                return if dy < 0.0 { -1 } else { 1 };
            }
        }
        if !response.hovered() || ui.clip_rect().height() < rect.height() {
            self.scroll = 0.0;
            return 0;
        }
        // Use raw wheel events so egui's smoothing tail never advances extra rows.
        ui.input_mut(|input| {
            if !input.modifiers.is_none() {
                return 0;
            }
            input.smooth_scroll_delta.y = 0.0;
            for event in &input.events {
                if let Event::MouseWheel { unit, delta, .. } = event {
                    self.scroll -= match unit {
                        MouseWheelUnit::Point => delta.y / theme::PICKER_ROW,
                        _ => delta.y,
                    };
                }
            }
            let step = self.scroll.trunc() as i32;
            self.scroll = self.scroll.fract();
            step.signum()
        })
    }
}

// ----------------------------- MARK: Wheel

fn draw(ui: &Ui, response: &Response, palette: &Palette, selected: Language, shift: f32) {
    let rect = response.rect;
    let row = rect.height() / 3.0;
    let center = rect.center();
    let painter = ui.painter_at(rect);
    let arrow = theme::PICKER_ARROW_WIDTH;
    let inset = arrow.min((rect.width() - 108.0).max(0.0) / 2.0);
    let band = rect.shrink2(vec2(inset, row));
    painter.rect_filled(band, theme::PICKER_RADIUS, palette.control_hover);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            theme::PICKER_RADIUS,
            Stroke::new(theme::FOCUS_RING, palette.accent),
            StrokeKind::Inside,
        );
    }

    for index in -2..=2 {
        let distance = index as f32 + shift;
        if distance.abs() >= 2.0 {
            continue;
        }
        let weight = 1.0 - distance.abs().min(1.0);
        let language = offset(selected, index);
        let size = (theme::PICKER_TEXT + weight * (theme::PICKER_SELECTED_TEXT - theme::PICKER_TEXT))
            .min(row * 0.65)
            .min(rect.width() / 8.0)
            .round();
        let color = if weight > 0.5 {
            palette.foreground
        } else {
            palette.muted
        };
        let text = painter.layout_no_wrap(
            language.text(Text::LanguageName).to_owned(),
            FontId::proportional(size),
            color,
        );
        let y = center.y + distance * row;
        let flag_width = size * 1.12;
        let x = center.x - (text.size().x + flag_width + 8.0) / 2.0;
        let flag = Rect::from_center_size(pos2(x + flag_width / 2.0, y), vec2(flag_width, flag_width * 0.66));
        flags::paint(&painter, flag, language, weight);
        painter.galley(pos2(flag.right() + 8.0, y - text.size().y / 2.0), text, color);
    }

    for direction in [-1.0, 1.0] {
        let x = rect.right() - arrow.min(rect.width() * 0.18) / 2.0;
        let y = center.y + direction * row * 0.4;
        let hovered = response
            .hover_pos()
            .is_some_and(|p| p.x > rect.right() - arrow && (p.y - center.y) * direction > 0.0);
        let color = if hovered { palette.foreground } else { palette.muted };
        painter.add(Shape::line(
            vec![pos2(x - 4.5, y), pos2(x, y + 4.0 * direction), pos2(x + 4.5, y)],
            Stroke::new(1.5, color),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, press};
    use eframe::egui::{self, MouseWheelSource, PointerButton, TouchPhase};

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
                    selected = picker.show(ui, ui.max_rect(), Palette::of(ui.ctx()), initial, motion);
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
