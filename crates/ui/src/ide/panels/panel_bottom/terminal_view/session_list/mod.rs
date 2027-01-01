use super::{Tab, TerminalAction, terminal_bar};
use app_design::theme::Accent;
use app_i18n::{Language, Text};
use app_terminal::SessionId;
use eframe::egui::{self, Ui, vec2};

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    tabs: &[Tab],
    selected: Option<SessionId>,
    mut popup: Option<&mut bool>,
) -> Option<TerminalAction> {
    let mut action = None;
    egui::ScrollArea::vertical()
        .min_scrolled_height(1.)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for tab in tabs.iter().filter(|t| !t.closing) {
                let id = tab.update.id;
                ui.push_id(id, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.;
                        let active = Some(id) == selected;
                        let mut button = egui::Button::new(&tab.name).frame(false).truncate();
                        if active {
                            button = button.fill(Accent::of(ui.ctx()).gamma_multiply(0.18));
                        }
                        let row = ui
                            .add_sized(vec2((ui.available_width() - 26.).max(1.), 24.), button)
                            .on_hover_text(&tab.name);
                        row.widget_info(|| {
                            egui::WidgetInfo::selected(egui::Role::Button, row.enabled(), active, &tab.name)
                        });
                        if active
                            && !ui.is_sizing_pass()
                            && let Some(focus) = popup.as_deref_mut()
                            && std::mem::take(focus)
                        {
                            row.request_focus();
                        }
                        if row.clicked() {
                            action = Some(TerminalAction::Select(id));
                        }
                        if terminal_bar::button(ui, lang, Text::TerminalClose).clicked() {
                            action = Some(TerminalAction::Close(id));
                        }
                    });
                });
            }
        });
    if action.is_some() && popup.is_some() {
        ui.close();
    }
    action
}
