use super::{Tab, TerminalAction, icons::Icon, terminal_bar};
use app_design::theme::{Accent, Palette};
use app_i18n::Language;
use app_terminal::SessionId;
use eframe::egui::{self, Atom, AtomExt as _, Ui, vec2};

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    tabs: &[Tab],
    selected: Option<SessionId>,
    trash: &mut Icon,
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
                        let background = ui.painter().add(egui::Shape::Noop);
                        let width = ui.available_width();
                        let inset = Atom::default().atom_size(vec2(9., 0.));
                        let button = egui::Button::new((inset, &tab.name, Atom::grow()))
                            .frame(false)
                            .truncate();
                        let row = ui
                            .add_sized(vec2((width - 30.).max(1.), 28.), button)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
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
                        let close = terminal_bar::button(ui, lang, trash);
                        if close.clicked() {
                            action = Some(TerminalAction::Close(id));
                        }
                        let palette = Palette::of(ui.ctx());
                        if active {
                            let rect = row.rect.with_max_x(row.rect.left() + width);
                            let fill = Accent::of(ui.ctx()).gamma_multiply(0.18);
                            ui.painter().set(background, egui::Shape::rect_filled(rect, 7., fill));
                        } else if row.hovered() {
                            ui.painter().set(
                                background,
                                egui::Shape::rect_filled(row.rect, 6., palette.control_hover),
                            );
                        }
                        if row.has_focus() && !row.hovered() {
                            ui.painter()
                                .rect_stroke(row.rect, 6., (1., palette.muted), egui::StrokeKind::Inside);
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
