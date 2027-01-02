use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{GitCommand, Shortcut};
use eframe::egui::{
    self, Button, Id, PointerButton, Popup, RichText, ScrollArea, TextEdit, Ui,
    text::{CCursor, CCursorRange},
    vec2,
};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) enum Primary {
    Commit { allowed: bool },
    Push { publish: bool, retry: bool },
    Sending { animate: bool, publish: bool },
}

impl Primary {
    pub(super) fn command(self) -> GitCommand {
        match self {
            Self::Commit { .. } => GitCommand::Commit,
            Self::Push { .. } | Self::Sending { .. } => GitCommand::ReviewPush,
        }
    }
}

pub(super) enum Intent {
    Commit(String, bool),
    Push(Option<Id>),
    Review(Option<Id>),
    AddRemote,
    GithubConnect(Option<Id>),
    #[cfg(any(test, debug_assertions))]
    GithubPreview(Option<Id>),
}

#[derive(Default)]
pub(super) struct Composer {
    pub(super) primary_key: Option<Shortcut>,
    drafts: HashMap<Id, String>,
    active: Option<Id>,
    smile: Option<egui::TextureHandle>,
}

impl Composer {
    pub(super) fn has_message(&self) -> bool {
        self.active
            .and_then(|key| self.drafts.get(&key))
            .is_some_and(|text| !text.is_empty())
    }

    pub(super) fn clear(&mut self) {
        if let Some(id) = self.active {
            self.drafts.remove(&id);
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        lang: Language,
        id: Id,
        primary: Primary,
        updating_index: bool,
        command: Option<GitCommand>,
    ) -> Option<Intent> {
        self.active = Some(id);
        if command == Some(GitCommand::FocusMessage) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let message = self.drafts.entry(id).or_default();
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - 32. - ui.spacing().item_spacing.x).max(20.);
            let mut output = ScrollArea::vertical()
                .id_salt(id)
                .max_height(54.)
                .auto_shrink([false, true])
                .max_width(width)
                .show(ui, |ui| {
                    TextEdit::multiline(message)
                        .id(id)
                        .desired_rows(1)
                        .desired_width(width - 10.)
                        .hint_text(lang.text(Text::GitMessage))
                        .show(ui)
                })
                .inner;
            if command == Some(GitCommand::FocusMessage) {
                output.response.scroll_to_me(None);
            }
            let trigger = ui
                .add(Button::new("").frame(false).min_size(vec2(24., 24.)))
                .on_hover_text(lang.text(Text::GitEmoji));
            trigger.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lang.text(Text::GitEmoji)));
            let color = if trigger.hovered() || trigger.has_focus() {
                Accent::of(ui.ctx())
            } else {
                Palette::of(ui.ctx()).muted
            };
            crate::ide::svg::paint_icon(
                ui,
                &mut self.smile,
                app_assets::icon!("layout/panels/explorer/git-smile.svg"),
                16.,
                egui::Rect::from_center_size(trigger.rect.center(), vec2(16., 16.)),
                color,
            );
            let pointer = trigger.clicked_by(PointerButton::Primary);
            if pointer {
                trigger.surrender_focus();
            }
            let mut chosen = None;
            let mut escape = false;
            Popup::menu(&trigger).align(egui::RectAlign::TOP_END).show(|ui| {
                for (i, symbol) in ["✨", "🐛", "⚡", "🔧", "📝", "✅", "🚀", "🌱"].iter().enumerate() {
                    let label = if ui.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(14.), symbol)) {
                        symbol.to_string()
                    } else {
                        format!("U+{:X}", symbol.chars().next().unwrap() as u32)
                    };
                    let item = ui.button(label);
                    if i == 0 && trigger.clicked() && !pointer {
                        item.request_focus();
                    }
                    escape |= (item.has_focus() || item.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if item.clicked() {
                        if item.clicked_by(PointerButton::Primary) {
                            item.surrender_focus();
                        }
                        chosen = Some(*symbol);
                        ui.close();
                    }
                }
            });
            if escape {
                trigger.request_focus();
            }
            if let Some(symbol) = chosen {
                let range = output
                    .state
                    .cursor
                    .char_range()
                    .map(|r| r.as_sorted_char_range())
                    .map(|r| r.start.0..r.end.0);
                let cursor = insert(message, range, symbol);
                output
                    .state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
                output.state.store(ui.ctx(), id);
                output.response.request_focus();
            }
        });
        let accent = Accent::current(ui.ctx());
        let theme = ui.ctx().theme();
        let color = accent.on_color(theme);
        let label = match primary {
            Primary::Commit { .. } => Text::GitCommit,
            Primary::Push { retry: true, .. } => Text::GitRetryPush,
            Primary::Push { publish: true, .. } => Text::GitPublish,
            Primary::Push { publish: false, .. } => Text::GitSend,
            Primary::Sending { publish: true, .. } => Text::GitPublishing,
            Primary::Sending { publish: false, .. } => Text::GitPushing,
        };
        let button = Button::new(RichText::new(lang.text(label)).strong().color(color))
            .fill(accent.color(theme))
            .min_size(vec2((ui.available_width() - 32.).max(20.), 28.));
        let ready = match primary {
            Primary::Commit { allowed } => allowed && !message.trim().is_empty() && !message.contains('\0'),
            Primary::Push { .. } => true,
            Primary::Sending { .. } => false,
        };
        let mut activate = command == Some(primary.command());
        let mut return_focus = None;
        let mut selected = None;
        ui.horizontal(|ui| {
            if matches!(primary, Primary::Sending { .. }) {
                ui.set_opacity(1.);
            }
            if updating_index {
                let opacity = ui.opacity();
                ui.disable();
                ui.set_opacity(opacity);
            }
            ui.spacing_mut().item_spacing.x = 2.;
            let r = ui.push_id(label, |ui| ui.add_enabled(ready, button)).inner;
            if matches!(primary, Primary::Sending { animate: true, .. }) && app_window::frame::is_visible(ui) {
                let rect = egui::Rect::from_center_size(r.rect.left_center() + vec2(15., 0.), vec2(16., 16.));
                egui::Spinner::new().color(color).paint_at(ui, rect);
            }
            if let Some(key) = self.primary_key {
                r.clone().on_hover_text(key.to_string());
            }
            if r.clicked_by(PointerButton::Primary) {
                r.surrender_focus()
            } else if activate || r.clicked() {
                return_focus = Some(r.id);
            }
            activate |= r.clicked() && !r.double_clicked() && !r.triple_clicked();
            let arrow = ui.add(
                Button::new(RichText::new("⌄").color(color))
                    .fill(accent.color(theme))
                    .min_size(vec2(28., 28.)),
            );
            let pointer = arrow.clicked_by(PointerButton::Primary);
            if pointer {
                arrow.surrender_focus()
            }
            let mut escape = false;
            Popup::menu(&arrow).align(egui::RectAlign::TOP_END).show(|ui| {
                let commit = matches!(primary, Primary::Commit { .. }) && ready;
                for key in [
                    Text::GitCommit,
                    Text::GitCommitPush,
                    Text::GitAddRemote,
                    Text::GitReview,
                    Text::GithubConnect,
                    #[cfg(any(test, debug_assertions))]
                    Text::GithubPreview,
                ] {
                    if key == Text::GitReview {
                        if !matches!(primary, Primary::Push { .. }) {
                            continue;
                        }
                    } else if !commit && matches!(key, Text::GitCommit | Text::GitCommitPush) {
                        continue;
                    }
                    let item = ui.button(lang.text(key));
                    if arrow.clicked() && !pointer && (key == Text::GitCommit || (!commit && key == Text::GitAddRemote))
                    {
                        item.request_focus()
                    }
                    if item.clicked() {
                        if item.clicked_by(PointerButton::Primary) {
                            item.surrender_focus()
                        }
                        if matches!(key, Text::GitReview | Text::GithubConnect | Text::GithubPreview)
                            && !item.clicked_by(PointerButton::Primary)
                        {
                            return_focus = Some(arrow.id);
                        }
                        selected = Some(key);
                        ui.close()
                    }
                    escape |= (item.has_focus() || item.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
                }
            });
            if escape {
                arrow.request_focus()
            }
        });
        if updating_index || !ui.is_enabled() {
            return None;
        }
        #[cfg(any(test, debug_assertions))]
        if selected == Some(Text::GithubPreview) {
            return Some(Intent::GithubPreview(return_focus));
        }
        if selected == Some(Text::GithubConnect) {
            return Some(Intent::GithubConnect(return_focus));
        }
        if selected == Some(Text::GitReview) {
            return Some(Intent::Review(return_focus));
        }
        if selected == Some(Text::GitAddRemote) {
            return Some(Intent::AddRemote);
        }
        if !ready || (!activate && selected.is_none()) {
            return None;
        }
        match primary {
            Primary::Commit { .. } => Some(Intent::Commit(message.clone(), selected == Some(Text::GitCommitPush))),
            Primary::Push { .. } => Some(Intent::Push(return_focus)),
            Primary::Sending { .. } => None,
        }
    }
}

fn insert(text: &mut String, range: Option<std::ops::Range<usize>>, symbol: &str) -> usize {
    let count = text.chars().count();
    let range = range.unwrap_or(count..count);
    let byte = |n| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    text.replace_range(byte(range.start)..byte(range.end), symbol);
    range.start.min(count) + symbol.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insert_at_unicode_selection_preserves_lines() {
        let mut message = "中é\n".repeat(2000);
        let old = message.clone();
        assert_eq!(insert(&mut message, Some(1..2), "🌱"), 2);
        assert_eq!(message, old.replacen('é', "🌱", 1));
        assert_eq!(insert(&mut message, None, "✨"), 6001);
    }
}

#[cfg(test)]
mod interaction {
    use super::*;
    use crate::test_support::{Window, find};
    use app_window::test_support::pointer;
    #[test]
    fn draft_survives_reopen_and_pointer_dismissal() {
        let window = Window::new(vec2(245., 330.), 1., 1.);
        let mut composer = Composer::default();
        let id = Id::unique("test-draft");
        let other = Id::unique("other");
        let lang = Language::ALL[0];
        let draw = |c: &mut Composer, key, events| {
            let mut submitted = None;
            let widgets = window.frame(events, |ui| {
                if let Some(Intent::Commit(text, false)) =
                    c.show(ui, lang, key, Primary::Commit { allowed: true }, false, None)
                {
                    submitted = Some(text);
                }
            });
            (widgets, submitted)
        };
        draw(&mut composer, id, vec![]);
        window.context().memory_mut(|m| m.request_focus(id));
        let text = "🌱 中\nsecond";
        draw(&mut composer, id, vec![egui::Event::Text(text.into())]);
        assert_eq!(composer.drafts[&id], text);
        draw(&mut composer, other, vec![]);
        assert_eq!(composer.drafts[&other], "");
        let (widgets, _) = draw(&mut composer, id, vec![]);
        let trigger = find(&widgets, lang.text(Text::GitEmoji)).rect.center();
        for pos in [trigger, egui::pos2(5., 310.)] {
            for down in [true, false] {
                assert!(draw(&mut composer, id, pointer(pos, Some(down))).1.is_none());
            }
        }
        assert!(!Popup::is_any_open(window.context()));
        assert!(window.context().memory(|m| m.focused().is_none()));
        let (widgets, _) = draw(&mut composer, id, vec![]);
        let pos = find(&widgets, lang.text(Text::GitCommit)).rect.center();
        draw(&mut composer, id, pointer(pos, Some(true)));
        assert_eq!(
            draw(&mut composer, id, pointer(pos, Some(false))).1.as_deref(),
            Some(text)
        );
        assert_eq!(composer.drafts[&id], text);
        composer.clear();
        assert!(!composer.drafts.contains_key(&id));
    }
}
