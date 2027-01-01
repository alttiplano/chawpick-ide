use super::TerminalAction;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_terminal::SessionId;
use eframe::egui::{self, Key, PointerButton, Popup, Response, Ui, vec2};
use std::{collections::HashMap, path::PathBuf};

pub(super) fn trigger(ui: &mut Ui, lang: Language, active: Option<&str>, available: f32) -> Response {
    let label = lang.text(Text::TerminalShells);
    let name = active.unwrap_or(label);
    let width = available.clamp(24., 152.);
    let (_, rect) = ui.allocate_space(vec2(width, 23.));
    let button = ui.interact(rect, ui.scope_id().with("terminal_shells"), egui::Sense::click());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, button.enabled(), label));
    if let Some(name) = active {
        ui.ctx()
            .accesskit_node_builder(button.id, |node| node.set_description(name));
    }
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&button));
    let palette = Palette::of(ui.ctx());
    if button.hovered() || open {
        ui.painter().rect_filled(rect, 4., palette.control_hover);
    }
    let border = if open || button.has_focus() {
        palette.muted
    } else {
        palette.muted.gamma_multiply(0.55)
    };
    ui.painter()
        .rect_stroke(rect, 4., (1., border), egui::StrokeKind::Inside);
    let mut arrow = rect.center();
    if width >= 56. {
        arrow.x = rect.right() - 12.;
        let text = egui::WidgetText::from(name).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            width - 32.,
            egui::TextStyle::Button,
        );
        let pos = rect.left_center() + vec2(8., -text.size().y * 0.5);
        ui.painter()
            .galley_with_override_text_color(pos, text, palette.foreground);
    }
    let stroke = (1.4, palette.foreground);
    for dx in [-4., 4.] {
        ui.painter()
            .line_segment([arrow + vec2(dx, -2.), arrow + vec2(0., 2.)], stroke);
    }
    button
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Default)]
pub(super) struct Picker {
    focus: bool,
}

impl Picker {
    pub fn show(
        &mut self,
        trigger: &Response,
        align: egui::RectAlign,
        contents: impl FnOnce(&mut Ui, &mut bool) -> Option<TerminalAction>,
    ) -> Option<TerminalAction> {
        let pointer = trigger.clicked_by(PointerButton::Primary);
        if trigger.clicked() {
            self.focus = !pointer;
        }
        let mut escape = false;
        let action = Popup::menu(trigger)
            .align(align)
            .width(196.)
            .show(|ui| {
                ui.set_width(196.);
                escape = ui.input(|i| i.key_pressed(Key::Escape));
                contents(ui, &mut self.focus)
            })
            .and_then(|r| r.inner);
        if pointer || trigger.ctx.input(|i| i.pointer.any_click()) && action.is_some() {
            trigger.surrender_focus();
        } else if escape || action.is_some() {
            trigger.request_focus();
        }
        action
    }
}

pub(super) fn choices(
    ui: &mut Ui,
    lang: Language,
    shells: &[PathBuf],
    paths: &HashMap<SessionId, PathBuf>,
    searching: bool,
    focus: &mut bool,
) -> Option<TerminalAction> {
    if searching || shells.is_empty() {
        ui.label(lang.text(if searching {
            Text::TerminalSearching
        } else {
            Text::TerminalFailed
        }));
        return None;
    }
    egui::ScrollArea::vertical()
        .max_height(220.)
        .show(ui, |ui| {
            for (i, path) in shells.iter().enumerate() {
                let mut name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if i == 0 {
                    name = format!("{name} ({})", lang.text(Text::TerminalDefault));
                }
                let count = paths.values().filter(|session| *session == path).count();
                let item = shell_button(ui, name, count).on_hover_text(path.display().to_string());
                if *focus && !ui.is_sizing_pass() {
                    item.request_focus();
                    *focus = false;
                }
                if item.clicked() {
                    ui.close();
                    return Some(TerminalAction::Shell(i));
                }
            }
            None
        })
        .inner
}

fn shell_button(ui: &mut Ui, name: String, count: usize) -> Response {
    let button = egui::Button::new(name).truncate();
    if count < 2 {
        return ui.add(button);
    }
    let accent = Accent::of(ui.ctx());
    let text = ui
        .painter()
        .layout_no_wrap(count.to_string(), egui::FontId::proportional(12.), accent);
    let badge = egui::Atom::custom(egui::IdSalt::new("count"), text.size() + vec2(12., 4.));
    let row = button
        .min_size(vec2(ui.available_width(), 0.))
        .right_text(badge)
        .atom_ui(ui);
    ui.ctx().accesskit_node_builder(row.response.id, |node| {
        node.set_description(text.text());
    });
    if let Some((_, rect)) = row.custom_rects().next() {
        ui.painter().rect_filled(rect, 5., accent.gamma_multiply(0.12));
        ui.painter().galley(rect.center() - text.size() * 0.5, text, accent);
    }
    row.response
}
