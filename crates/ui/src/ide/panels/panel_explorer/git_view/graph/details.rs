use super::{Commit, Graph, Language, Text, paint};
use app_design::theme::{Accent, Palette};
use eframe::egui::{self, Button, Key, PointerButton, Popup, Response, ScrollArea, Tooltip, Ui, vec2};

fn action(trigger: &Response, item: &Response) {
    if trigger.clicked_by(PointerButton::Primary) || item.clicked_by(PointerButton::Primary) {
        trigger.surrender_focus();
        item.surrender_focus();
    } else if trigger.clicked() {
        item.request_focus();
    } else if item.clicked()
        || ((item.has_focus() || item.lost_focus()) && trigger.ctx.input(|i| i.key_pressed(Key::Escape)))
    {
        trigger.request_focus();
    }
}

pub(super) fn menu(ui: &mut Ui, lang: Language) -> bool {
    let title = lang.text(Text::GitGraphMenu);
    let menu = ui
        .add(Button::new("•••").frame(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(title);
    menu.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    let mut refresh = false;
    Popup::menu(&menu).show(|ui| {
        let item = ui.button(lang.text(Text::RefreshExplorer));
        action(&menu, &item);
        if item.clicked() {
            refresh = true;
            ui.close();
        }
    });
    refresh
}

fn describe(ui: &mut Ui, c: &Commit) {
    ui.set_max_width(310.);
    ui.strong(&c.subject);
    ui.label(&c.author);
    ui.weak(&c.date);
    if !c.labels.is_empty() {
        ui.label(c.labels.join(" · "));
    }
    ui.monospace(&c.id);
}

impl Graph {
    pub(super) fn row(&mut self, ui: &mut Ui, index: usize, height: f32, lang: Language) {
        let (commit, row) = &self.rows[index];
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let response = ui
            .interact(
                rect,
                ui.scope_id().with(("git-commit", &commit.id)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &commit.subject));
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 4., Palette::of(ui.ctx()).control_hover);
        }
        if response.has_focus() {
            ui.painter()
                .rect_stroke(rect, 4., (1., Accent::of(ui.ctx())), egui::StrokeKind::Inside);
        }
        paint::draw(ui, rect, row, commit, self.lanes.width);
        let stats = self.stats.as_ref().filter(|(id, _)| *id == commit.id);
        if response.clicked() && stats.is_none() {
            self.detail = Some(commit.id.clone());
        }
        let popup = Popup::menu(&response).show(|ui| {
            ui.set_max_width(310.);
            ScrollArea::vertical()
                .max_height(180.)
                .show(ui, |ui| describe(ui, commit));
            if let Some((_, Some(s))) = stats {
                ui.label(lang.text_with(
                    Text::GitGraphStats,
                    &[
                        ("files", &s.files.to_string()),
                        ("added", &s.added.to_string()),
                        ("removed", &s.removed.to_string()),
                    ],
                ));
            }
            let copy = ui.button(lang.text(Text::GitGraphCopy));
            action(&response, &copy);
            if copy.clicked() {
                ui.ctx().copy_text(commit.id.clone());
                ui.close();
            }
        });
        if popup.is_none() {
            if response.has_focus() {
                Tooltip::for_widget(&response).show(|ui| describe(ui, commit));
            } else {
                response.on_hover_ui(|ui| describe(ui, commit));
            }
        }
    }
}
