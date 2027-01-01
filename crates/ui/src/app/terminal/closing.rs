use super::Terminals;
use crate::app::{App, Exit};
use app_i18n::{Language, Text};
use app_terminal::{Activity, SessionId, State};
use eframe::egui::{self, PointerButton};

enum Scope {
    One(SessionId),
    All(Exit),
}

pub(super) struct Prompt {
    scope: Scope,
    restore: Option<egui::Id>,
    opened: bool,
}

fn at_risk(state: State) -> bool {
    matches!(
        state,
        State::Starting | State::Running(Activity::Active | Activity::Unknown | Activity::WaitingForInput)
    )
}

impl App {
    pub(in crate::app) fn intercept_close(&self, reopening: bool) -> bool {
        self.editor.intercept_close(reopening)
            || (!reopening && !self.editor.window_close_approved && self.terminals.protected())
    }

    // Ask before the editor stages discards. Approval only permits the next
    // confirmation; the actual project/profile change or final shutdown stops PTYs.
    pub(in crate::app) fn request_exit(&mut self, exit: Exit, ctx: &egui::Context) {
        if self.editor.can_request_exit(&exit)
            && let Some(exit) = self.terminals.request_exit(exit, ctx)
        {
            self.editor.request_exit(exit);
        }
    }
}

impl Terminals {
    pub(in crate::app) fn protected(&self) -> bool {
        self.prompting()
            || self.view.code.starting
            || self.discovery.as_ref().is_some_and(|job| job.launch)
            || self
                .view
                .tabs()
                .any(|tab| !tab.closing && self.sessions.state(tab.update.id).is_some_and(at_risk))
    }

    pub(in crate::app) fn prompting(&self) -> bool {
        self.prompt.is_some()
    }

    fn request_exit(&mut self, exit: Exit, ctx: &egui::Context) -> Option<Exit> {
        if let Some(prompt) = &self.prompt
            && (!matches!(exit, Exit::Expired) || matches!(prompt.scope, Scope::All(Exit::Expired)))
        {
            return None;
        }
        self.agents.cancel_launch(&mut self.view.code);
        if let Some(job) = &mut self.discovery {
            job.launch = false;
        }
        self.prompt = None;
        if !self.protected() {
            return Some(exit);
        }
        self.ask(Scope::All(exit), ctx);
        None
    }

    pub(super) fn request_close(&mut self, id: SessionId, ctx: &egui::Context) {
        if self.prompting() {
            return;
        }
        if let Some(state) = self.sessions.state(id) {
            if at_risk(state) {
                self.ask(Scope::One(id), ctx);
            } else {
                self.finish_close(id);
            }
        }
    }

    fn finish_close(&mut self, id: SessionId) {
        self.sessions.close(id);
        self.view.bottom.close(id);
        self.view.code.close(id);
    }

    fn ask(&mut self, scope: Scope, ctx: &egui::Context) {
        let restore = if ctx.input(|i| i.pointer.any_click()) {
            None
        } else {
            ctx.memory(|m| m.focused())
        };
        self.prompt = Some(Prompt {
            scope,
            restore,
            opened: false,
        });
        ctx.request_repaint();
    }

    pub(in crate::app) fn review(&mut self, ctx: &egui::Context, lang: Language) -> Option<Exit> {
        let prompt = self.prompt.as_ref()?;
        let affected = |id: SessionId| {
            let included = match prompt.scope {
                Scope::One(target) => id == target,
                Scope::All(_) => true,
            };
            included && self.sessions.state(id).is_some_and(at_risk)
        };
        if !self.view.tabs().any(|tab| affected(tab.update.id)) {
            return self.resolve(true, false, ctx);
        }
        let mut opened = prompt.opened;
        let modal = egui::Modal::new(egui::Id::unique("terminal-close")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 48.).clamp(100., 380.));
            ui.heading(lang.text(Text::TerminalConfirmTitle));
            ui.label(lang.text(Text::TerminalConfirmBody));
            egui::ScrollArea::vertical().max_height(160.).show(ui, |ui| {
                for tab in self.view.tabs() {
                    if affected(tab.update.id) {
                        if tab.update.target == app_terminal::Target::Agent {
                            ui.monospace(lang.text_with(Text::AgentSessionTitle, &[("name", &tab.name)]));
                        } else {
                            ui.monospace(&tab.name);
                        }
                    }
                }
            });
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button(lang.text(Text::Cancel));
                if !opened && !ui.is_sizing_pass() {
                    opened = true;
                    if prompt.restore.is_some() {
                        cancel.request_focus();
                    }
                }
                if cancel.clicked() {
                    return Some((false, cancel.clicked_by(PointerButton::Primary)));
                }
                let confirm = ui.button(lang.text(Text::TerminalConfirm));
                confirm
                    .clicked()
                    .then(|| (true, confirm.clicked_by(PointerButton::Primary)))
            })
            .inner
        });
        self.prompt.as_mut()?.opened = opened;
        let (confirm, pointer) = if modal.should_close() {
            (false, modal.backdrop_response.clicked_by(PointerButton::Primary))
        } else {
            modal.inner?
        };
        self.resolve(confirm, pointer, ctx)
    }

    fn resolve(&mut self, confirm: bool, pointer: bool, ctx: &egui::Context) -> Option<Exit> {
        let prompt = self.prompt.take()?;
        if !pointer
            && !confirm
            && let Some(id) = prompt.restore
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        ctx.request_repaint();
        match (confirm, prompt.scope) {
            (true, Scope::One(id)) => {
                self.finish_close(id);
                None
            }
            (true, Scope::All(exit)) => Some(exit),
            (false, Scope::All(Exit::Restart)) => Some(Exit::CancelRestart),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use app_tasks::{Executor, Priority};
    use app_window::test_support::pointer;
    use std::sync::mpsc;

    #[test]
    fn silence_or_startup_is_not_proof_of_idle() {
        assert!(at_risk(State::Starting));
        for activity in [Activity::Active, Activity::Unknown, Activity::WaitingForInput] {
            assert!(at_risk(State::Running(activity)));
        }
        assert!(!at_risk(State::Running(Activity::IdleConfirmed)));
        assert!(!at_risk(State::Exited(app_terminal::Exit::Code(0))));
        assert!(!at_risk(State::Failed(app_terminal::Error::Program)));
        assert!(!at_risk(State::Closing));
    }

    #[test]
    fn cancel_then_confirm_only_the_affected_sessions() {
        let root = tempfile::tempdir().unwrap();
        let mut project = app_project::Session::default();
        super::super::tests::open(&mut project, root.path());
        let executor = Executor::new(1);
        let hold = executor.group(Priority::Interactive, 1);
        let (release, wait) = mpsc::channel::<()>();
        hold.submit(move |_| {
            let _ = wait.recv();
        })
        .unwrap();
        let mut terminals = Terminals::new(&executor, || {});
        terminals.sync(&project);
        terminals.view.bottom.shells.push("./missing".into());
        terminals.open(0);
        terminals.open(0);
        let agent = terminals
            .sessions
            .open(
                app_terminal::Target::Agent,
                app_terminal::Program::new("./missing"),
                Default::default(),
            )
            .unwrap();
        terminals.view.code.add(
            app_terminal::Update {
                id: agent,
                target: app_terminal::Target::Agent,
                state: State::Starting,
                screen: None,
            },
            crate::ide::AgentAction::Known(app_preferences::Agent::Codex),
        );
        let a = terminals.view.bottom.sessions.tabs[0].update.id;
        let b = terminals.view.bottom.sessions.tabs[1].update.id;
        for (lang, theme) in Language::ALL
            .into_iter()
            .zip([egui::Theme::Light, egui::Theme::Dark, egui::Theme::Light])
        {
            let window = Window::new(crate::MIN_SIZE, 1., 1.);
            window.set_theme(theme);
            let ctx = window.context();
            assert!(terminals.request_exit(Exit::Restart, ctx).is_none());
            let mut result = None;
            let mut draw = |events| {
                window.frame(events, |ui| {
                    if let Some(exit) = terminals.review(ui.ctx(), lang) {
                        result = Some(exit);
                    }
                })
            };
            draw(vec![]);
            let widgets = draw(vec![]);
            find(&widgets, "missing");
            find(&widgets, "missing 2");
            find(&widgets, &lang.text_with(Text::AgentSessionTitle, &[("name", "Codex")]));
            draw(press(egui::Key::Escape));
            assert!(matches!(result, Some(Exit::CancelRestart)));
            assert!(terminals.request_exit(Exit::Window, ctx).is_none());
            assert!(terminals.request_exit(Exit::SignOut, ctx).is_none());
            let mut result = None;
            let mut draw = |events| {
                window.frame(events, |ui| {
                    if let Some(exit) = terminals.review(ui.ctx(), lang) {
                        result = Some(exit);
                    }
                })
            };
            draw(vec![]);
            let widgets = draw(vec![]);
            let confirm = find(&widgets, lang.text(Text::TerminalConfirm)).rect;
            assert!(window.screen().contains_rect(confirm));
            for down in [true, false] {
                draw(pointer(confirm.center(), Some(down)));
            }
            assert!(matches!(result, Some(Exit::Window)));
            let mut editor = crate::app::editor::Editor::new(&Executor::default(), || {});
            let path = root.path().join("draft");
            std::fs::write(&path, "original").unwrap();
            let docs = editor.view(14).documents.unwrap();
            docs.open(
                path.clone(),
                app_editor::Buffer::build(["original"], false, || false).unwrap(),
                app_project::inspect(&path).unwrap().unwrap(),
            );
            docs.active_mut().unwrap().replace(0..0, "edit");
            editor.request_exit(result.unwrap());
            let mut draw = |events| {
                window.frame(events, |ui| {
                    assert!(editor.dialogs(ui.ctx(), lang).is_none());
                })
            };
            draw(vec![]);
            let controls = draw(vec![]);
            let cancel = find(&controls, lang.text(Text::Cancel)).rect.center();
            for down in [true, false] {
                draw(pointer(cancel, Some(down)));
            }
            assert!(editor.protected());
            assert!(editor.can_request_exit(&Exit::Window));
            assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
            for id in [a, b, agent] {
                assert_eq!(terminals.sessions.state(id), Some(State::Starting));
            }
        }
        let ctx = egui::Context::default();
        terminals.request_close(agent, &ctx);
        terminals.resolve(false, true, &ctx);
        assert_eq!(terminals.view.code.sessions.selected, Some(agent));
        terminals.request_close(agent, &ctx);
        terminals.resolve(true, true, &ctx);
        assert_eq!(terminals.sessions.state(agent), Some(State::Closing));
        assert!(terminals.view.bottom.action.is_none());
        assert!(terminals.view.code.sessions.selected.is_none());
        assert_eq!(terminals.view.bottom.sessions.selected, Some(b));
        terminals.request_close(a, &ctx);
        terminals.resolve(false, true, &ctx);
        assert_eq!(terminals.sessions.state(a), Some(State::Starting));
        terminals.request_close(a, &ctx);
        terminals.resolve(true, true, &ctx);
        assert_eq!(terminals.sessions.state(a), Some(State::Closing));
        assert_eq!(terminals.sessions.state(b), Some(State::Starting));
        assert_eq!(terminals.view.bottom.sessions.selected, Some(b));
        assert!(terminals.view.bottom.action.is_none());
        terminals.request_close(b, &ctx);
        terminals.resolve(false, true, &ctx);
        assert_eq!(terminals.view.bottom.sessions.selected, Some(b));
        assert!(terminals.view.bottom.action.is_none());
        terminals.request_close(b, &ctx);
        terminals.resolve(true, true, &ctx);
        assert!(terminals.view.bottom.sessions.selected.is_none());
        assert!(matches!(
            terminals.view.bottom.action,
            Some(crate::ide::TerminalAction::Hide)
        ));
        drop(release);
        terminals.shutdown();
    }
}
