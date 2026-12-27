use super::{Edit, Editor, Recorder};
use crate::View;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{Controls, Wheel};
use egui::{
    Align, Align2, Button, CursorIcon, FontId, Frame, Key, Layout, Modifiers, Response, RichText, Sense, Ui,
    WidgetInfo, vec2,
};

const HEIGHT: f32 = 40.;

impl Editor {
    pub(super) fn tabs(&mut self, ui: &mut Ui, view: &mut View<'_>, recorder: &mut Recorder) {
        let lang = view.language;
        let controls = &view.store.preferences().controls;
        if self.edit.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.edit = None;
        }
        let mut pending = None;
        crate::components::card(ui)
            .inner_margin(6)
            .corner_radius(16)
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), HEIGHT),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        pending = self.action(ui, controls, lang, recorder);
                        let width = ui.available_width();
                        ui.allocate_ui_with_layout(vec2(width, HEIGHT), Layout::left_to_right(Align::Center), |ui| {
                            let mut scroll = egui::ScrollArea::horizontal()
                                .animated(false)
                                .min_scrolled_width(0.)
                                .auto_shrink([false, false]);
                            if pending.is_some() && !self.reveal_tab {
                                scroll = scroll.horizontal_scroll_offset(0.);
                            }
                            scroll.show(ui, |ui| {
                                let focus = self.choices(ui, controls, lang, recorder);
                                if let Some(changed) = self.name_field(ui, controls, lang, width, focus) {
                                    pending = Some(changed);
                                    recorder.cancel();
                                }
                            });
                        });
                    },
                );
            });
        if let Some(changed) = pending {
            view.store.set_controls(changed);
            ui.ctx().request_repaint();
        }
    }

    fn action(
        &mut self,
        ui: &mut Ui,
        controls: &Controls,
        lang: Language,
        recorder: &mut Recorder,
    ) -> Option<Controls> {
        let default = self.index == 0;
        let enabled = !controls.wheels[self.index].has_unavailable()
            && (!default || controls.wheels[0].slots != Wheel::DEFAULT_SLOTS);
        let action = if default { Text::ResetWheel } else { Text::RemoveWheel };
        if matches!(self.edit, Some(Edit::Confirm)) && (!enabled || text_button(ui, lang, Text::Cancel, true).clicked())
        {
            self.edit = None;
        }
        let clicked = text_button(ui, lang, action, enabled).clicked();
        if !default && self.edit.is_none() && controls.wheels.len() > 2 {
            for (symbol, label, to) in [
                ("→", Text::MoveWheelRight, self.index + 1),
                ("←", Text::MoveWheelLeft, self.index - 1),
            ] {
                let available = (1..controls.wheels.len()).contains(&to);
                let button = ui.add_enabled(available, Button::new(symbol).min_size(vec2(28., 28.)));
                button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, available, lang.text(label)));
                if button.on_hover_text(lang.text(label)).clicked() {
                    let mut changed = controls.clone();
                    if changed.move_wheel(self.index, to) {
                        recorder.cancel();
                        self.index = to;
                        self.reveal_tab = true;
                        return Some(changed);
                    }
                }
            }
        }
        if !clicked || !enabled {
            return None;
        }
        recorder.cancel();
        if !matches!(self.edit, Some(Edit::Confirm)) {
            self.edit = Some(Edit::Confirm);
            return None;
        }
        let mut changed = controls.clone();
        if default {
            changed.reset_default_wheel();
        } else {
            changed.delete_wheel(self.index);
        }
        *self = Self::default();
        Some(changed)
    }

    fn choices(&mut self, ui: &mut Ui, controls: &Controls, lang: Language, recorder: &mut Recorder) -> bool {
        ui.spacing_mut().button_padding.x = 18.;
        let mut focus = false;
        for (i, wheel) in controls.wheels.iter().enumerate() {
            let selected = i == self.index;
            let button = Button::selectable(selected, RichText::new(&wheel.name).size(16.))
                .min_size(vec2(82., HEIGHT))
                .corner_radius(13)
                .wrap_mode(egui::TextWrapMode::Extend);
            let tab = if selected {
                ui.scope(|ui| {
                    // egui adjusts padding for the stroke before applying button overrides.
                    let widgets = &mut ui.visuals_mut().widgets;
                    widgets.hovered = widgets.inactive;
                    widgets.active = widgets.inactive;
                    ui.add(button.stroke(egui::Stroke::NONE))
                })
                .inner
                .on_hover_cursor(CursorIcon::Default)
            } else {
                ui.add(button).on_hover_cursor(CursorIcon::PointingHand)
            };
            if selected && tab.has_focus() && !tab.hovered() {
                let center = tab.rect.center_bottom() - vec2(0., 4.);
                ui.painter()
                    .hline(center.x - 10. ..=center.x + 10., center.y, (2., Accent::of(ui.ctx())));
            }
            if tab.gained_focus() || (selected && self.reveal_tab) {
                tab.scroll_to_me(None);
            }
            if (!selected && tab.clicked()) || (i != 0 && tab.double_clicked()) {
                *self = Self {
                    index: i,
                    ..Self::default()
                };
                recorder.cancel();
                if i != 0 && tab.double_clicked() {
                    self.edit = Some(Edit::Rename(wheel.name.clone()));
                    focus = true;
                }
            }
        }
        self.reveal_tab = false;
        let available = controls.wheels.len() < Controls::MAX_WHEELS;
        let label = lang.text(Text::AddWheel);
        ui.spacing_mut().button_padding.x = 6.;
        let add = ui.add_enabled(
            available,
            Button::new(RichText::new("+").size(23.).color(Accent::of(ui.ctx())))
                .frame(false)
                .min_size(vec2(HEIGHT, HEIGHT)),
        );
        add.widget_info(|| WidgetInfo::labeled(egui::Role::Button, available, label));
        if add
            .on_hover_text(label)
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            recorder.cancel();
            self.edit = Some(Edit::Add(String::new()));
            focus = true;
        }
        focus
    }

    fn name_field(
        &mut self,
        ui: &mut Ui,
        controls: &Controls,
        lang: Language,
        width: f32,
        focus: bool,
    ) -> Option<Controls> {
        let renaming = matches!(self.edit, Some(Edit::Rename(_)));
        let Some(Edit::Add(name) | Edit::Rename(name)) = &mut self.edit else {
            return None;
        };
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let mut submit = false;
        let field = Frame::new()
            .fill(palette.background)
            .stroke((1., accent))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(name)
                        .char_limit(24)
                        .frame(Frame::NONE)
                        .desired_width((width - 195.).clamp(96., 210.))
                        .min_size(vec2(0., 28.))
                        .align(Align2::LEFT_CENTER)
                        .hint_text(lang.text(Text::WheelName)),
                );
                if focus {
                    edit.request_focus();
                }
                let name = name.trim();
                let (valid, label) = if renaming {
                    (controls.can_rename_wheel(self.index, name), Text::RenameWheel)
                } else {
                    (controls.can_add_wheel(name), Text::AddWheel)
                };
                let enter = ui.add_enabled(
                    valid,
                    Button::new(Key::Enter.name())
                        .corner_radius(6)
                        .min_size(vec2(60., 26.))
                        .fill(palette.control_hover)
                        .stroke(egui::Stroke::NONE),
                );
                enter.widget_info(|| WidgetInfo::labeled(egui::Role::Button, valid, lang.text(label)));
                let clicked = enter.on_hover_cursor(CursorIcon::PointingHand).clicked();
                let pressed = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if pressed && !valid {
                    edit.request_focus();
                }
                submit = valid && (clicked || pressed);
            });
        let cancel = text_button(ui, lang, Text::Cancel, true);
        if focus {
            ui.scroll_to_rect(field.response.rect.union(cancel.rect), None);
        }
        if submit {
            let mut changed = controls.clone();
            if renaming {
                changed.rename_wheel(self.index, name.trim());
            } else {
                changed.wheels.push(Wheel::empty(name.trim().to_owned()));
                self.index = changed.wheels.len() - 1;
                self.slot = Some(super::Target::Slot(0));
                self.actions = None;
            }
            self.edit = None;
            return Some(changed);
        }
        if cancel.clicked() {
            self.edit = None;
        }
        None
    }
}

fn text_button(ui: &mut Ui, lang: Language, action: Text, enabled: bool) -> Response {
    let label = lang.text(action);
    let palette = Palette::of(ui.ctx());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(16.), palette.foreground);
    let (rect, response) = ui.allocate_exact_size(
        vec2(galley.size().x + 24., HEIGHT),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let ink = if !enabled {
        palette.muted
    } else if matches!(action, Text::Cancel) {
        if response.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 13., palette.control_pressed);
        } else if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 13., palette.control_hover);
        }
        palette.muted
    } else if matches!(action, Text::RemoveWheel) {
        let pressed = response.is_pointer_button_down_on();
        let (ink, tint) = palette.danger_colors(pressed);
        if pressed || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 13., tint);
        }
        ink
    } else if response.hovered() || response.has_focus() {
        Accent::of(ui.ctx())
    } else {
        palette.foreground
    };
    let pos = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size()).min;
    ui.painter().galley_with_override_text_color(pos, galley, ink);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::{Window, find, pointer};
    use egui::{Shape, Theme};

    #[test]
    fn delete_and_cancel_keep_their_colors_independently_of_the_accent() {
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        for theme in [Theme::Light, Theme::Dark] {
            window.set_theme(theme);
            Accent::Green.apply(window.context());
            let palette = Palette::for_theme(theme);
            for (action, normal, pressed) in [
                (Text::RemoveWheel, palette.danger, palette.danger_pressed),
                (Text::Cancel, palette.muted, palette.muted),
            ] {
                let draw = |ui: &mut Ui| {
                    text_button(ui, Language::English, action, true);
                };
                let label = Language::English.text(action);
                let pos = find(&window.run(vec![], draw).widgets, label).rect.center();
                for (events, expected) in [
                    (vec![egui::Event::PointerGone], normal),
                    (pointer(pos, None), normal),
                    (pointer(pos, Some(true)), pressed),
                    (pointer(pos, Some(false)), normal),
                ] {
                    let output = window.run(events, draw);
                    assert!(output.shapes.iter().any(|item| matches!(&item.shape,
                        Shape::Text(t) if t.galley.text() == label && t.override_text_color == Some(expected)
                    )));
                }
            }
        }
    }
}
