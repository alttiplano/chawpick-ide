mod header;

use crate::sections::{account, appearance, audio, chat, general};
use crate::{
    Action, View,
    sections::{Category, keybindings::Keys},
    sidebar::Sidebar,
};
use app_design::theme::{Accent, Palette};
use app_i18n::Text;
use app_preferences::SaveState;
use egui::{Align, RichText, ScrollArea, Ui, UiBuilder};

pub(crate) const HEADER_CONTROL_Y: f32 = 28.;

#[derive(Default)]
pub(crate) struct Content {
    pub keys: Keys,
    pub chat: chat::Chat,
    wheel: crate::sections::action_wheel::Editor,
    audio: audio::Audio,
    appearance: appearance::Appearance,
    sound: Option<app_audio::Sound>,
    confirm: bool,
    glow: crate::components::BottomGlow,
    last_scroll: Option<f32>,
    pending_since: Option<f64>,
    pub action: Option<Action>,
}

impl Content {
    // The app already repaints while the writer is pending. Avoid flashing on fast writes.
    fn show_saving(&mut self, save: SaveState, now: f64) -> bool {
        if save != SaveState::Pending {
            self.pending_since = None;
            return false;
        }
        now - *self.pending_since.get_or_insert(now) >= 0.5
    }

    pub fn show(&mut self, ui: &mut Ui, nav: &mut Sidebar, jump: Option<Text>, view: &mut View<'_>) {
        if jump.is_some() {
            if nav.category != Category::Audio {
                self.audio = audio::Audio::default();
            }
            self.keys.clear_search();
            self.sound = None;
            self.confirm = false;
        }
        let rect = ui.max_rect();
        let compact = rect.width() < 540.;
        let padding = if compact { 14 } else { 32 };
        let top = rect.top() + if compact { 56. } else { 72. };
        let mut bar = ui.new_child(UiBuilder::new().id_salt("header").max_rect(rect.with_max_y(top)));
        let can_reset = nav.category == Category::Keys && view.store.preferences().controls.has_custom_shortcuts();
        if header::show(&mut bar, view.language, nav.category, can_reset) {
            self.keys.recorder.reset(view.store);
        }
        let mut area = rect.with_min_y(top + 8.).with_max_y(rect.bottom() - 12.);
        let save = view.store.save_state();
        if self.show_saving(save, ui.input(|i| i.time)) {
            // Keep controls stationary while the writer finishes between pointer events.
            let line = area
                .with_min_y(top - 12.)
                .with_max_y(top + 6.)
                .shrink2(egui::vec2(padding as f32, 0.));
            bar.put(
                line,
                egui::Label::new(RichText::new(view.language.text(Text::SavingLocal)).size(11.).weak()).truncate(),
            );
        } else if save == SaveState::Failed {
            let mut notice = ui.new_child(
                UiBuilder::new()
                    .id_salt("save_state")
                    .max_rect(area.shrink2(egui::vec2(padding as f32, 0.))),
            );
            notice.horizontal_wrapped(|ui| {
                ui.label(view.language.text(Text::SaveError));
                if ui.button(view.language.text(Text::TryAgain)).clicked() {
                    view.store.retry_failed_save();
                }
            });
            area.min.y = notice.min_rect().bottom() + 4.;
        }
        let mut body = ui.new_child(UiBuilder::new().id_salt("body").max_rect(area));
        let groups = crate::sections::groups(nav.category);
        let mut active = groups[0];
        let mut last = active;
        let mut scroll = ScrollArea::vertical()
            .id_salt(nav.category)
            .auto_shrink([false, false])
            .animated(false);
        if jump == Some(active) || self.last_scroll.is_none() {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let output = scroll.show(&mut body, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(padding, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (index, &group) in groups.iter().enumerate() {
                        // Filtered fixed shortcuts already appear with the global search results.
                        if group == Text::FixedKeys && self.keys.filtering() {
                            continue;
                        }
                        last = group;
                        let shortcuts = matches!(group, Text::GlobalKeys | Text::FixedKeys);
                        if index > 0 {
                            ui.add_space(match group {
                                Text::GlobalKeys => 52.,
                                Text::FixedKeys => 49.,
                                _ => 29.,
                            });
                        }
                        let y = ui.next_widget_position().y;
                        if y <= area.top() + 12. {
                            active = group;
                        }
                        if jump == Some(group) {
                            ui.scroll_to_cursor(Some(Align::TOP));
                        }
                        let title = if group == Text::FixedKeys {
                            Text::FixedShortcuts
                        } else {
                            group
                        };
                        let heading = RichText::new(view.language.text(title))
                            .size(if compact { 16. } else { 18. })
                            .strong();
                        if group == nav.group {
                            let title = ui.label(heading.color(Palette::of(ui.ctx()).foreground));
                            let center = title.rect.right_center() + egui::vec2(10.5, 0.);
                            ui.painter().circle_filled(center, 2.5, Accent::of(ui.ctx()));
                        } else {
                            ui.label(heading);
                        }
                        if group == Text::GlobalKeys {
                            self.keys.search(ui, y, view.language);
                        }
                        ui.add_space(if shortcuts { 14. } else { 8. });
                        let enter_group = nav.enter_content && group == nav.group && group != Text::Wheels;
                        if enter_group {
                            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
                        }
                        ui.push_id(group as u32, |ui| match nav.category {
                            Category::Keys => self.keys.show(ui, group, view),
                            Category::Wheel => {
                                let wheel_nav = if nav.enter_content && nav.group == Text::Wheels {
                                    crate::sections::action_wheel::Navigation::Enter
                                } else if nav.in_content && nav.group == Text::Wheels {
                                    crate::sections::action_wheel::Navigation::Active
                                } else if nav.in_content {
                                    crate::sections::action_wheel::Navigation::FocusedOnly
                                } else {
                                    crate::sections::action_wheel::Navigation::Inactive
                                };
                                self.wheel.show(ui, group, view, &mut self.keys.recorder, wheel_nav);
                            }
                            Category::Appearance => self.appearance.show(ui, group, view),
                            Category::General => general::show(ui, group, view, &mut self.action, &mut self.sound),
                            Category::Account => account::show(ui, group, view, &mut self.confirm, &mut self.action),
                            Category::Audio => self.audio.show(ui, group, view, &mut self.sound, &mut self.action),
                            Category::Chat => self.chat.show(ui, view.language),
                            Category::Pet => crate::sections::pet::show(ui, group, view),
                        });
                        if enter_group {
                            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                        }
                    }
                    ui.add_space(22.);
                });
        });
        self.glow.show(ui, rect, &output, view.motion);
        if jump.is_none() && crate::components::at_bottom(&output) {
            active = last;
        }
        // A short section may already be visible and unable to align with the top.
        // Keep an explicit selection until the user actually scrolls the pane.
        let offset = output.state.clamped_offset().y;
        let moved = self
            .last_scroll
            .replace(offset)
            .is_some_and(|old| (offset - old).abs() > 0.01);
        if jump.is_none() && moved && nav.group != active {
            nav.group = active;
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn saving_label_waits_for_a_slow_write_and_resets_after_completion_or_failure() {
    let mut content = Content::default();
    assert!(!content.show_saving(SaveState::Pending, 0.0));
    assert!(!content.show_saving(SaveState::Saved, 0.1));
    assert!(!content.show_saving(SaveState::Pending, 1.0));
    assert!(!content.show_saving(SaveState::Pending, 1.49));
    assert!(content.show_saving(SaveState::Pending, 1.5));
    assert!(!content.show_saving(SaveState::Failed, 1.51));
    assert!(!content.show_saving(SaveState::Pending, 2.0));
    assert!(content.show_saving(SaveState::Pending, 2.6));
    assert!(!content.show_saving(SaveState::Saved, 2.7));
}
