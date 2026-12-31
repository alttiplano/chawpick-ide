use super::{Action, Input};
use app_i18n::{Language, Text};
use app_terminal::Paste;
use eframe::egui::{Context, Id, Modal, PointerButton};

pub(super) struct Prompt {
    paste: Option<Paste>,
    opened: bool,
}

impl Input {
    pub(super) fn paste(&mut self, text: &str) -> bool {
        match Paste::new(text) {
            Some(paste) if !paste.multiline() => {
                self.queue(Action::Paste(paste));
                false
            }
            paste => {
                self.prompt = Some(Prompt { paste, opened: false });
                true
            }
        }
    }

    pub fn cancel_paste(&mut self) {
        self.prompt = None;
    }

    pub fn prompt_open(&self) -> bool {
        self.prompt.is_some()
    }

    pub fn dialog(&mut self, ctx: &Context, owner: Id, language: Language) {
        let Some(prompt) = &mut self.prompt else { return };
        let review = prompt.paste.is_some();
        let (title, message, dismiss) = if review {
            (Text::TerminalPasteTitle, Text::TerminalPasteMessage, Text::Cancel)
        } else {
            (Text::TerminalPasteBlocked, Text::TerminalPasteLimit, Text::Close)
        };
        let dialog = Modal::new(owner.with("paste")).show(ctx, |ui| {
            ui.set_width(350_f32.min(ui.ctx().content_rect().width() - 48.).max(80.));
            ui.heading(language.text(title));
            ui.label(language.text(message));
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button(language.text(dismiss));
                if !prompt.opened && !ui.is_sizing_pass() {
                    prompt.opened = true;
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    return Some((false, cancel.clicked_by(PointerButton::Primary)));
                }
                if review {
                    let confirm = ui.button(language.text(Text::TerminalPasteConfirm));
                    if confirm.clicked() {
                        return Some((true, confirm.clicked_by(PointerButton::Primary)));
                    }
                }
                None
            })
            .inner
        });
        let (confirm, pointer) = if dialog.should_close() {
            (false, dialog.backdrop_response.clicked_by(PointerButton::Primary))
        } else if let Some(button) = dialog.inner {
            button
        } else {
            return;
        };
        if let Some(prompt) = self.prompt.take()
            && confirm
            && let Some(paste) = prompt.paste
        {
            self.queue(Action::Paste(paste));
        }
        if !pointer {
            ctx.memory_mut(|m| m.request_focus(owner));
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::components::terminal_surface::Selection;
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    use eframe::egui::{Event, Key, Sense, vec2};

    fn frame(
        window: &Window,
        input: &mut Input,
        lang: Language,
        events: Vec<Event>,
    ) -> Vec<crate::test_support::Widget> {
        window.frame(events, |ui| {
            let id = Id::unique("paste-owner");
            let rect = ui.allocate_space(vec2(300., 200.)).1;
            ui.interact(rect, id, Sense::click_and_drag());
            if !input.prompt_open() {
                input.keyboard(ui, false, &mut Selection::default(), true);
            }
            input.dialog(ui.ctx(), id, lang);
        })
    }

    #[test]
    fn paste_requires_explicit_approval_and_never_displays_clipboard_contents() {
        for lang in Language::ALL {
            let window = Window::new(crate::MIN_SIZE, 1., 1.);
            let mut input = Input::default();
            let paste = || Event::Paste("first\r\nsecond".into());
            let mut events = vec![paste()];
            events.extend(press(Key::Enter));
            frame(&window, &mut input, lang, events);
            frame(&window, &mut input, lang, vec![]);
            assert!(input.pending.is_empty());
            frame(&window, &mut input, lang, press(Key::Escape));
            assert!(!input.prompt_open() && input.pending.is_empty());
            assert_eq!(
                window.context().memory(|m| m.focused()),
                Some(Id::unique("paste-owner"))
            );
            frame(&window, &mut input, lang, vec![paste()]);
            frame(&window, &mut input, lang, vec![]);
            let widgets = frame(&window, &mut input, lang, vec![]);
            assert!(
                widgets
                    .iter()
                    .all(|w| !w.text.contains("first") && !w.text.contains("second"))
            );
            let pos = find(&widgets, lang.text(Text::TerminalPasteConfirm)).rect.center();
            for down in [true, false] {
                frame(&window, &mut input, lang, pointer(pos, Some(down)));
            }
            assert!(!input.prompt_open());
            assert!(matches!(input.pending.pop_front(),Some(Action::Paste(p)) if p.multiline()));
            assert!(input.pending.is_empty());
            frame(&window, &mut input, lang, vec![Event::Paste("a\x1b[201~b".into())]);
            let widgets = frame(&window, &mut input, lang, vec![]);
            assert!(widgets.iter().all(|w| w.text != lang.text(Text::TerminalPasteConfirm)));
            assert!(input.prompt_open());
            input.cancel_paste();
            assert!(input.pending.is_empty());
        }
    }
}
