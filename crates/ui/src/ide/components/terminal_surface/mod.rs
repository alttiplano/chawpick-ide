mod grid;
mod input;
mod links;
mod paint;
mod selection;
mod tabs;
pub(crate) use tabs::{Tab, Tabs};

use app_terminal::{Error, Screen, SessionId, Sessions, Target, Update};
use eframe::egui::{self, Id, Response, Sense, Ui};
use grid::Grid;
use input::Input;
use selection::Selection;

/// One view per session. Retain it across panel switches and discard it with its ID.
pub struct TerminalSurface {
    id: SessionId,
    rows: paint::Rows,
    selection: Selection,
    links: links::Links,
    input: Input,
}

impl TerminalSurface {
    pub fn new(id: SessionId) -> Self {
        Self {
            id,
            rows: Default::default(),
            selection: Default::default(),
            links: Default::default(),
            input: Default::default(),
        }
    }

    /// Draw the last update retained by the owner, without polling the PTY.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        update: &Update,
        typography: app_preferences::Typography,
        language: app_i18n::Language,
    ) -> Option<Response> {
        if self.id != update.id {
            return None;
        }
        let screen = update.screen.as_ref()?;
        let (_, rect) = ui.allocate_space(ui.available_size());
        let Some(grid) = Grid::new(ui, rect, typography.terminal_size).filter(|_| ui.is_rect_visible(rect)) else {
            self.hide(ui.ctx());
            return None;
        };
        let live = matches!(update.state, app_terminal::State::Running(_));
        if live {
            self.input.resize(screen, grid.size);
        } else {
            self.input = Input::default();
        }
        let id = Id::unique(("terminal-surface", self.id));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let enabled = !self.input.prompt_open()
            && ui.is_enabled()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.top_modal_layer().is_none());
        self.selection.validate(screen);
        if enabled {
            if response.is_pointer_button_down_on() || response.clicked_by(egui::PointerButton::Primary) {
                response.request_focus();
            } else if response.has_focus() && ui.input(|i| i.pointer.primary_pressed()) {
                // The editor needs the initial press to set its selection anchor before release.
                response.surrender_focus();
            }
            if !live
                || !self
                    .input
                    .mouse(ui, &response, &grid, screen.mouse_tracking, &mut self.selection)
            {
                self.selection.pointer(ui, &response, &grid, screen);
            }
        }
        let focused = enabled && response.has_focus();
        self.input.focus(live && focused);
        if focused {
            lock_focus(ui.ctx(), id, update.target);
            self.input
                .keyboard(ui, screen.reports_key_releases(), &mut self.selection, live);
        }
        self.rows.paint(ui, &grid, screen, &self.selection, focused);
        self.input.dialog(ui.ctx(), id, language);
        if focused && live && !self.input.prompt_open() {
            self.input.composition(ui, &grid, screen);
        }
        if enabled && !self.input.prompt_open() && !(live && screen.mouse_tracking) {
            Some(self.links.show(ui, response, &grid, screen, language))
        } else {
            self.links = Default::default();
            Some(response.on_hover_cursor(egui::CursorIcon::Text))
        }
    }

    /// Release keyboard capture before hiding the surface. Keep selection and scrollback.
    pub fn hide(&mut self, ctx: &egui::Context) {
        ctx.memory_mut(|m| m.surrender_focus(Id::unique(("terminal-surface", self.id))));
        self.input.focus(false);
        self.input.cancel_paste();
        self.links = Default::default();
    }

    /// Dispatch after layout. Busy requests stay with this ID until the next wake.
    pub fn flush(&mut self, sessions: &Sessions) -> Result<(), Error> {
        self.input.flush(sessions, self.id)
    }
}

fn lock_focus(ctx: &egui::Context, id: Id, target: Target) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("terminal-focus"), (id, target)));
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        )
    });
}

pub(in crate::ide) fn focused(ctx: &egui::Context) -> bool {
    focused_target(ctx).is_some()
}

pub(in crate::ide) fn focused_target(ctx: &egui::Context) -> Option<Target> {
    let focused = ctx.memory(|m| m.focused())?;
    let (id, target) = ctx.data(|d| d.get_temp::<(Id, Target)>(Id::unique("terminal-focus")))?;
    (focused == id).then_some(target)
}
