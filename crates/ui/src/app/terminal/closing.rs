use super::Terminals;
use crate::app::{App, Exit};
use crate::ide::Tab;
use app_design::{components::confirmation, theme::Palette};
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
    probe: Option<std::sync::mpsc::Receiver<Activity>>,
}

fn at_risk(state: State) -> bool {
    matches!(
        state,
        State::Starting | State::Running(Activity::Active | Activity::Unknown | Activity::WaitingForInput)
    )
}

impl App {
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
        if matches!(exit, Exit::Window) {
            self.prompt = None;
            return Some(exit);
        }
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
            restore,
            opened: false,
            probe: match scope {
                Scope::One(id) => self.sessions.check_shell(id).ok(),
                Scope::All(_) => None,
            },
            scope,
        });
        ctx.request_repaint();
    }

    pub(in crate::app) fn review(&mut self, ctx: &egui::Context, lang: Language) -> Option<Exit> {
        let prompt = self.prompt.as_mut()?;
        if let Some(probe) = &prompt.probe {
            match probe.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Ok(Activity::IdleConfirmed) => return self.resolve(true, false, ctx),
                _ => prompt.probe = None,
            }
        }
        let affected = |id: SessionId| {
            let included = match prompt.scope {
                Scope::One(target) => id == target,
                Scope::All(_) => true,
            };
            included && self.sessions.state(id).is_some_and(at_risk)
        };
        let mut tabs = self.view.tabs().filter(|tab| affected(tab.update.id)).peekable();
        let Some(first) = tabs.next() else {
            drop(tabs);
            return self.resolve(true, false, ctx);
        };
        let mut opened = prompt.opened;
        let palette = Palette::of(ctx);
        let modal = egui::Modal::new(egui::Id::unique("terminal-close"))
            .frame(confirmation::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 72.).clamp(200., 344.));
                if tabs.peek().is_none() {
                    single_session(ui, lang, palette, &session_name(first, lang));
                } else {
                    multiple_sessions(ui, lang, palette, std::iter::once(first).chain(tabs));
                }
                let [cancel, confirm] =
                    confirmation::actions(ui, lang.text(Text::Cancel), lang.text(Text::TerminalConfirm));
                if !opened && !ui.is_sizing_pass() {
                    opened = true;
                    if prompt.restore.is_some() {
                        cancel.request_focus();
                    }
                }
                for (button, accepted) in [(cancel, false), (confirm, true)] {
                    confirmation::focus_ring(ui, &button);
                    if button.clicked() {
                        return Some((accepted, button.clicked_by(PointerButton::Primary)));
                    }
                }
                None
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

fn session_name(tab: &Tab, lang: Language) -> String {
    if tab.update.target == app_terminal::Target::Agent {
        lang.text_with(Text::AgentSessionTitle, &[("name", &tab.name)])
    } else {
        tab.name.clone()
    }
}

fn single_session(ui: &mut egui::Ui, lang: Language, palette: &Palette, name: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        terminal_icon(ui, palette);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let mut title = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Heading.resolve(ui.style());
            let subtle = palette.foreground.lerp_to_gamma(palette.muted, 0.25);
            let (before, after) = lang
                .text(Text::TerminalCloseTitle)
                .split_once("{name}")
                .expect("localized session name");
            for (text, color) in [(before, subtle), (name, palette.foreground), (after, subtle)] {
                title.append(text, 0., egui::TextFormat::simple(font.clone(), color));
            }
            ui.add(egui::Label::new(title).wrap());
            ui.colored_label(palette.muted, lang.text(Text::TerminalCloseBody));
        });
    });
}

fn multiple_sessions<'a>(ui: &mut egui::Ui, lang: Language, palette: &Palette, tabs: impl Iterator<Item = &'a Tab>) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        terminal_icon(ui, palette);
        ui.add(
            egui::Label::new(
                egui::RichText::new(lang.text(Text::TerminalConfirmTitle))
                    .heading()
                    .color(palette.foreground),
            )
            .wrap(),
        );
    });
    ui.add_space(8.);
    ui.colored_label(palette.muted, lang.text(Text::TerminalConfirmBody));
    ui.add_space(6.);
    egui::Frame::new()
        .fill(palette.control_hover)
        .corner_radius(6)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 260.).clamp(40., 160.))
                .show(ui, |ui| {
                    for tab in tabs {
                        let name = session_name(tab, lang);
                        ui.add(
                            egui::Label::new(egui::RichText::new(name).monospace().color(palette.foreground)).wrap(),
                        );
                    }
                });
        });
}

fn terminal_icon(ui: &mut egui::Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(36.), egui::Sense::hover());
    let painter = ui.painter();
    let at = |x, y| rect.center() + egui::vec2(x, y);
    let stroke = egui::Stroke::new(1.6, palette.danger);
    painter.circle_filled(rect.center(), 18., palette.danger_colors(false).1);
    painter.rect_stroke(rect.shrink2(egui::vec2(9., 11.)), 2., stroke, egui::StrokeKind::Middle);
    painter.add(egui::Shape::line(vec![at(-5., -3.), at(-2., 0.), at(-5., 3.)], stroke));
    painter.line_segment([at(0., 3.), at(5., 3.)], stroke);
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
        let root = crate::test_support::project_tempdir();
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
            let exit = review_close_prompts(&mut terminals, &window, lang, a, b);
            cancel_editor_exit(&window, lang, root.path().join("draft"), exit);
            for id in [a, b, agent] {
                assert_eq!(terminals.sessions.state(id), Some(State::Starting));
            }
        }
        close_individual_sessions(&mut terminals, agent, a, b);
        drop(release);
        terminals.shutdown();
    }

    fn review_close_prompts(
        terminals: &mut Terminals,
        window: &Window,
        lang: Language,
        a: SessionId,
        b: SessionId,
    ) -> Exit {
        let ctx = window.context();
        terminals.request_close(b, ctx);
        let mut draw_one = |events| {
            window.frame(events, |ui| {
                assert!(terminals.review(ui.ctx(), lang).is_none());
            })
        };
        draw_one(vec![]);
        let widgets = draw_one(vec![]);
        let title = lang.text_with(Text::TerminalCloseTitle, &[("name", "missing 2")]);
        let heading = find(&widgets, &title).rect;
        let body = find(&widgets, lang.text(Text::TerminalCloseBody)).rect;
        let cancel = find(&widgets, lang.text(Text::Cancel)).rect;
        assert!(body.bottom() <= cancel.top());
        assert!(body.bottom() - heading.top() <= 38., "{heading:?} {body:?}");
        draw_one(press(egui::Key::Escape));
        assert!(!terminals.prompting());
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
        terminals.request_close(a, ctx);
        assert!(terminals.prompting());
        let window_exit = terminals.request_exit(Exit::Window, ctx);
        assert!(matches!(window_exit, Some(Exit::Window)));
        assert!(!terminals.prompting());
        assert!(terminals.request_exit(Exit::Restart, ctx).is_none());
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
        let cancel = find(&widgets, lang.text(Text::Cancel)).rect;
        let last = find(&widgets, &lang.text_with(Text::AgentSessionTitle, &[("name", "Codex")])).rect;
        assert!(last.bottom() < cancel.top());
        assert!(cancel.right() < confirm.left());
        assert_eq!(cancel.height(), app_design::theme::BUTTON_HEIGHT);
        assert_eq!(cancel.y_range(), confirm.y_range());
        assert!(window.screen().contains_rect(confirm));
        for down in [true, false] {
            draw(pointer(confirm.center(), Some(down)));
        }
        assert!(matches!(result, Some(Exit::Restart)));
        window_exit.unwrap()
    }

    fn cancel_editor_exit(window: &Window, lang: Language, path: std::path::PathBuf, exit: Exit) {
        let mut editor = crate::app::editor::Editor::new(&Executor::default(), || {});
        std::fs::write(&path, "original").unwrap();
        let docs = editor.view(14).documents.unwrap();
        docs.open(
            path.clone(),
            app_editor::Buffer::build(["original"], false, || false).unwrap(),
            app_project::inspect(&path).unwrap().unwrap(),
        );
        docs.active_mut().unwrap().replace(0..0, "edit");
        editor.request_exit(exit);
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
    }

    fn close_individual_sessions(terminals: &mut Terminals, agent: SessionId, a: SessionId, b: SessionId) {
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
    }
}
