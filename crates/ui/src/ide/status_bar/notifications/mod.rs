pub(crate) mod floating;
pub(crate) mod state;

#[cfg(test)]
mod tests;

use app_design::components::notice::{
    NOTICE_CARD_WIDTH, NOTICE_GROUP_GAP, NOTICE_GROUP_INSET, NOTICE_OFFSET, NoticeCard, NoticeWidth, group_frame,
    panel_close_button,
};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, CursorIcon, FontId, Key, Rect, Response, Sense, Ui, pos2, vec2};

pub(crate) use floating::FloatingNotice;
pub(crate) use state::{Alerts, NotificationAction, NotificationEntry, NotificationId, NotificationStore};

const BELL: &str = app_assets::icon!("layout/icons-status-bar/bell.svg");
const EMPTY_SIZE: egui::Vec2 = vec2(320.0, 162.0);
const BADGE_HEIGHT: f32 = 13.0;
const BADGE_PILL_WIDTH: f32 = 18.0;

#[derive(Default)]
pub(super) struct Notifications {
    open: bool,
    store: NotificationStore,
    floating: floating::FloatingQueue,
    bell: Option<egui::TextureHandle>,
    illustration: Option<egui::TextureHandle>,
}

impl Notifications {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn push_floating(&mut self, notice: FloatingNotice) {
        self.floating.push(notice);
    }

    pub(super) fn sync(&mut self, owner: Option<&str>, alerts: Alerts) {
        if self.store.sync_owner(owner) {
            self.floating.clear();
        }
        self.store.sync_alerts(alerts);
    }

    #[cfg(test)]
    pub(super) fn store_mut(&mut self) -> &mut NotificationStore {
        &mut self.store
    }

    #[cfg(test)]
    pub(super) fn store(&self) -> &NotificationStore {
        &self.store
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        bar: Rect,
        language: Language,
        owner: Option<&str>,
        alerts: Alerts,
        floating_blocked: bool,
    ) -> Option<NotificationAction> {
        self.sync(owner, alerts);

        let width = bar.height() - (bar.right() - ui.max_rect().right());
        let (id, slot) = ui.allocate_space(vec2(width, ui.available_height()));
        let area = Rect::from_min_max(pos2(slot.left(), bar.top()), bar.max);
        let trigger = ui
            .interact(area, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if trigger.clicked() {
            self.open = !self.open;
        }
        trigger.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.open, language.text(Text::Notifications))
        });

        let color = highlight(ui, &trigger, self.open);
        let icon = Rect::from_center_size(area.center(), vec2(16.0, 16.0));
        super::paint_icon(ui, &mut self.bell, BELL, 16.0, icon, color);
        paint_unread_indicator(ui, area, icon, self.store.unread_count());

        if !self.open {
            self.floating.show(ui, language, floating_blocked);
            return None;
        }

        // Pause any pending temporary toast while the notification center is open.
        self.floating.show(ui, language, true);

        let visible_count = self.store.visible_count();
        let outcome = match visible_count {
            0 => self.show_empty(ui, id, area, language),
            1 => self.show_single(ui, id, language),
            _ => self.show_group(ui, id, language),
        };

        let mut changed = false;
        for read_id in outcome.marked_read {
            if self.store.mark_read(&read_id) {
                changed = true;
            }
        }
        if let Some(dismiss_id) = outcome.dismissed {
            self.store.dismiss(&dismiss_id);
            changed = true;
        }

        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        if escape || outcome.close_clicked {
            self.open = false;
            trigger.request_focus();
        } else if !trigger.clicked() && !outcome.internal_interaction && outcome.clicked_elsewhere {
            self.open = false;
        } else if trigger.clicked()
            && trigger.has_focus()
            && let Some(focus_id) = outcome.initial_focus
        {
            ui.memory_mut(|m| m.request_focus(focus_id));
        }

        if changed || !self.open {
            ui.ctx().request_repaint();
        }
        outcome.action
    }

    fn show_empty(&mut self, ui: &Ui, id: egui::Id, area: Rect, language: Language) -> PanelOutcome {
        let mut sizing_pass = false;
        let popup = egui::Area::new(id.with("notifications_empty"))
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(area.right_top() - vec2(8.0, 6.0))
            .default_size(EMPTY_SIZE)
            .order(egui::Order::Foreground)
            .sense(Sense::hover())
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                sizing_pass = ui.is_sizing_pass();
                let palette = Palette::of(ui.ctx());
                let frame = egui::Frame::popup(ui.style())
                    .fill(palette.background)
                    .corner_radius(7)
                    .stroke((1.0, palette.muted.gamma_multiply(0.32)))
                    .inner_margin(12);
                frame
                    .show(ui, |ui| {
                        ui.set_min_size(EMPTY_SIZE - frame.total_margin().sum());
                        let close = header(ui, language);
                        self.empty_state(ui, language);
                        close
                    })
                    .inner
            });
        if sizing_pass {
            ui.ctx().request_discard("notification empty sizing");
        }
        PanelOutcome {
            close_clicked: popup.inner.clicked(),
            clicked_elsewhere: popup.response.clicked_elsewhere(),
            initial_focus: Some(popup.inner.id),
            ..Default::default()
        }
    }

    fn show_single(&self, ui: &Ui, id: egui::Id, language: Language) -> PanelOutcome {
        let entry = &self.store.entries()[0];
        let screen = ui.ctx().content_rect();
        let card_width = NOTICE_CARD_WIDTH.min((screen.width() - 32.0).max(180.0));
        let anchor = screen.right_bottom() + NOTICE_OFFSET;
        let area_id = id.with("notifications_single");
        let prev_size = ui.ctx().memory(|m| m.area_rect(area_id)).map(|r| r.size());

        let mut outcome = PanelOutcome::default();
        let mut sizing_pass = false;
        let popup = egui::Area::new(area_id)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(anchor)
            .default_width(card_width)
            .order(egui::Order::Foreground)
            .sense(Sense::hover())
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                sizing_pass = ui.is_sizing_pass();
                let resp = draw_entry(ui, entry, language, card_width);
                if !sizing_pass {
                    outcome.marked_read.push(entry.id.clone());
                }
                if resp.dismissed {
                    outcome.dismissed = Some(entry.id.clone());
                    outcome.internal_interaction = true;
                }
                if resp.action_clicked {
                    outcome.action = entry.action;
                    outcome.internal_interaction = true;
                }
                outcome.initial_focus = resp.dismiss_id;
            });
        if sizing_pass || prev_size.is_some_and(|old| (old - popup.response.rect.size()).length() > 0.5) {
            ui.ctx().request_discard("notification single layout");
        }
        outcome.clicked_elsewhere = popup.response.clicked_elsewhere();
        outcome
    }

    fn show_group(&self, ui: &Ui, id: egui::Id, language: Language) -> PanelOutcome {
        let screen = ui.ctx().content_rect();
        let outer_max_w = (screen.width() - 32.0).max(204.0);
        let card_width = NOTICE_CARD_WIDTH.min((outer_max_w - 2.0 * f32::from(NOTICE_GROUP_INSET)).max(180.0));
        let max_list_height = (screen.height() - 140.0).clamp(96.0, 360.0);
        let anchor = screen.right_bottom() + NOTICE_OFFSET;
        let area_id = id.with("notifications_group");
        let prev_size = ui.ctx().memory(|m| m.area_rect(area_id)).map(|r| r.size());

        let mut outcome = PanelOutcome::default();
        let mut sizing_pass = false;
        let popup = egui::Area::new(area_id)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(anchor)
            .default_width(card_width + 2.0 * f32::from(NOTICE_GROUP_INSET))
            .order(egui::Order::Foreground)
            .sense(Sense::hover())
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                sizing_pass = ui.is_sizing_pass();
                group_frame(ui)
                    .show(ui, |ui| {
                        ui.set_width(card_width);
                        let close = header(ui, language);
                        ui.add_space(NOTICE_GROUP_GAP);
                        egui::ScrollArea::vertical()
                            .id_salt("notifications_list")
                            .max_height(max_list_height)
                            .min_scrolled_height(max_list_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = NOTICE_GROUP_GAP;
                                let visible_clip = ui.clip_rect();
                                let effective_width = card_width.min(ui.available_width()).max(180.0);
                                for entry in self.store.entries() {
                                    let resp = ui
                                        .push_id(&entry.id, |ui| draw_entry(ui, entry, language, effective_width))
                                        .inner;
                                    if !sizing_pass {
                                        let visible_h = resp.rect.intersect(visible_clip).height();
                                        if visible_h >= resp.rect.height().min(16.0) {
                                            outcome.marked_read.push(entry.id.clone());
                                        }
                                    }
                                    if resp.dismissed {
                                        outcome.dismissed = Some(entry.id.clone());
                                        outcome.internal_interaction = true;
                                    }
                                    if resp.action_clicked {
                                        outcome.action = entry.action;
                                        outcome.internal_interaction = true;
                                    }
                                }
                            });
                        close
                    })
                    .inner
            });
        if sizing_pass || prev_size.is_some_and(|old| (old - popup.response.rect.size()).length() > 0.5) {
            ui.ctx().request_discard("notification group layout");
        }
        outcome.close_clicked = popup.inner.clicked();
        outcome.initial_focus = Some(popup.inner.id);
        outcome.clicked_elsewhere = popup.response.clicked_elsewhere();
        outcome
    }

    fn empty_state(&mut self, ui: &mut Ui, language: Language) {
        let accent = Accent::of(ui.ctx());
        let center = ui.max_rect().center() + vec2(0.0, -4.0);
        let icon = Rect::from_center_size(center, vec2(32.0, 32.0));
        super::paint_icon(ui, &mut self.illustration, BELL, 16.0, icon, accent);
        for side in [-1.0, 1.0] {
            for slope in [-1.0, 1.0] {
                let start = center + vec2(17.0 * side, -5.0 + 4.0 * slope);
                ui.painter()
                    .line_segment([start, start + vec2(5.0 * side, 2.0 * slope)], (1.8, accent));
            }
        }
        ui.add_space((icon.bottom() + 12.0 - ui.cursor().top()).max(0.0));
        ui.vertical_centered(|ui| {
            ui.colored_label(Palette::of(ui.ctx()).muted, language.text(Text::NoNotifications));
        });
    }
}

#[derive(Default)]
struct PanelOutcome {
    close_clicked: bool,
    clicked_elsewhere: bool,
    internal_interaction: bool,
    initial_focus: Option<egui::Id>,
    marked_read: Vec<NotificationId>,
    dismissed: Option<NotificationId>,
    action: Option<NotificationAction>,
}

fn draw_entry(
    ui: &mut Ui,
    entry: &NotificationEntry,
    language: Language,
    width: f32,
) -> app_design::components::notice::NoticeResponse {
    let message = entry.content.resolve(language);
    let detail = entry.detail.map(|key| language.text(key));
    let action = entry.action.map(|action| action.label(language));
    let dismiss_label = language.text_with(Text::DismissNotification, &[("notification", &message)]);
    NoticeCard::new(entry.tone, entry.icon, &message)
        .detail(detail)
        .action(action)
        .dismiss_label(Some(&dismiss_label))
        .progress(entry.progress)
        .width(NoticeWidth::Fixed(width))
        .show(ui)
}

fn paint_unread_indicator(ui: &Ui, area: Rect, icon: Rect, unread: usize) {
    if unread == 0 {
        return;
    }
    let ctx = ui.ctx();
    let accent = Accent::current(ctx);
    let fill = accent.color(ctx.theme());
    let ink = accent.on_color(ctx.theme());
    let painter = ui.painter();

    if unread == 1 {
        painter.circle_filled(icon.right_top(), 3.0, fill);
        return;
    }

    let (text, size, font_size) = if unread <= 9 {
        (unread.to_string(), vec2(BADGE_HEIGHT, BADGE_HEIGHT), 9.5)
    } else {
        ("9+".to_owned(), vec2(BADGE_PILL_WIDTH, BADGE_HEIGHT), 8.5)
    };
    let right_top = pos2(area.right() - 1.0, area.top() + 1.0);
    let badge = Rect::from_min_max(
        pos2(right_top.x - size.x, right_top.y),
        pos2(right_top.x, right_top.y + size.y),
    );
    painter.rect_filled(badge, BADGE_HEIGHT * 0.5, fill);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(font_size),
        ink,
    );
}

fn header(ui: &mut Ui, language: Language) -> Response {
    ui.horizontal(|ui| {
        ui.set_height(26.0);
        ui.strong(language.text(Text::Notifications));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            panel_close_button(ui, language.text(Text::Close))
        })
        .inner
    })
    .inner
}

fn highlight(ui: &Ui, button: &Response, active: bool) -> egui::Color32 {
    let palette = Palette::of(ui.ctx());
    let rect = button.rect.shrink(2.0);
    if active || button.hovered() || button.has_focus() {
        ui.painter().rect_filled(rect, 5.0, palette.control_hover);
        if button.has_focus() {
            ui.painter()
                .rect_stroke(rect, 5.0, (1.0, Accent::of(ui.ctx())), egui::StrokeKind::Inside);
        }
        palette.foreground
    } else {
        palette.muted
    }
}
