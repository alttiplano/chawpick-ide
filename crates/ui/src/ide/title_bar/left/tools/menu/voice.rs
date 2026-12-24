use std::{sync::mpsc, thread, time::Duration};

use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_voice::{InstallError, Voice};
use eframe::egui::{self, Align2, Key, Rect, Response, Sense, Ui, pos2, vec2};

use super::{key, navigate, style};

const WIDTH: f32 = 184.;
const HOVER_DELAY: f64 = 0.18;

type Choices = Result<Vec<&'static Voice>, InstallError>;

enum List {
    Loading(mpsc::Receiver<Choices>),
    Ready(Choices),
}

impl List {
    fn start(ctx: &egui::Context, language: Language) -> Self {
        // Each opening owns its receiver. Closing drops it, so late results cannot replace a new list.
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let job = thread::Builder::new().name("local-voices".into()).spawn(move || {
            let result =
                std::panic::catch_unwind(|| app_voice::installed(language)).unwrap_or(Err(InstallError::WorkerStopped));
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
        match job {
            Ok(_) => Self::Loading(rx),
            Err(_) => Self::Ready(Err(InstallError::WorkerStopped)),
        }
    }

    fn poll(&mut self) {
        if let Self::Loading(rx) = self {
            match rx.try_recv() {
                Ok(result) => *self = Self::Ready(result),
                Err(mpsc::TryRecvError::Disconnected) => *self = Self::Ready(Err(InstallError::WorkerStopped)),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Picker {
    list: Option<List>,
    hover_since: Option<f64>,
    dismissed: bool,
    focus: bool,
}

impl Picker {
    pub(super) fn is_open(&self) -> bool {
        self.list.is_some()
    }

    pub(super) fn row(&mut self, ui: &mut Ui, language: Language, selected: Option<&str>) -> Response {
        let response = style::row(ui, language.text(Text::Voice), 8.);
        let end = response.rect.right_center() - vec2(14., 0.);
        let name = selected
            .and_then(app_voice::find)
            .filter(|v| v.speaks(language))
            .map_or(language.text(Text::VoiceNone), |v| v.name);
        let color = Palette::of(ui.ctx()).muted;
        ui.painter().text(
            end - vec2(14., 0.),
            Align2::RIGHT_CENTER,
            name,
            egui::TextStyle::Button.resolve(ui.style()),
            color,
        );
        ui.painter().add(egui::Shape::line(
            vec![end - vec2(2., 4.), end + vec2(2., 0.), end + vec2(-2., 4.)],
            (1.4, color),
        ));
        if !response.hovered() {
            self.hover_since = None;
            self.dismissed = false;
        }
        let activate = response.clicked() || (response.has_focus() && key(ui, Key::ArrowRight));
        if !self.is_open() && (activate || self.hover_ready(ui, &response)) {
            self.list = Some(List::start(ui.ctx(), language));
            self.focus = activate;
        }
        response
    }

    fn hover_ready(&mut self, ui: &Ui, row: &Response) -> bool {
        if self.dismissed || !row.hovered() {
            return false;
        }
        let now = ui.input(|i| i.time);
        let remaining = *self.hover_since.get_or_insert(now) + HOVER_DELAY - now;
        if remaining <= 0. {
            return true;
        }
        ui.ctx().request_repaint_after(Duration::from_secs_f64(remaining));
        false
    }

    fn close(&mut self, row: &Response) {
        self.list = None;
        self.dismissed = true;
        row.request_focus();
        row.ctx.request_repaint();
    }

    pub(super) fn overlay(
        &mut self,
        ui: &Ui,
        language: Language,
        selected: Option<&str>,
        row: &Response,
        menu: Rect,
    ) -> (Option<&'static str>, bool) {
        let Some(list) = &mut self.list else {
            return (None, false);
        };
        if key(ui, Key::Escape) || key(ui, Key::ArrowLeft) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            self.close(row);
            return (None, false);
        }
        list.poll();
        let screen = ui.ctx().content_rect();
        let pos = position(menu, row.rect, screen);
        let popup = egui::Area::new(row.id.with("voices"))
            .fixed_pos(pos)
            .default_width(WIDTH)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .sense(Sense::hover())
            .show(ui.ctx(), |ui| {
                let frame = style::frame(ui);
                frame
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - frame.total_margin().sum().x);
                        ui.spacing_mut().item_spacing.y = 2.;
                        match list {
                            List::Loading(_) => {
                                ui.label(language.text(Text::VoiceLoading));
                            }
                            List::Ready(Ok(voices)) if voices.is_empty() => {
                                ui.label(language.text(Text::VoiceEmpty));
                            }
                            List::Ready(Ok(voices)) => {
                                let mut buttons = Vec::with_capacity(voices.len());
                                for voice in voices {
                                    let button = style::row(ui, voice.name, 32.);
                                    if Some(voice.id) == selected {
                                        style::check(
                                            ui,
                                            button.rect.left_center() + vec2(15., 0.),
                                            Accent::of(ui.ctx()),
                                        );
                                    }
                                    if button.clicked() {
                                        return Some(voice.id);
                                    }
                                    buttons.push(button);
                                }
                                navigate(ui, &buttons, std::mem::take(&mut self.focus));
                            }
                            List::Ready(Err(_)) => {
                                ui.label(language.text(Text::VoiceReadError));
                                let retry = style::row(ui, language.text(Text::TryAgain), 8.);
                                if std::mem::take(&mut self.focus) {
                                    retry.request_focus();
                                }
                                if retry.clicked() {
                                    *list = List::start(ui.ctx(), language);
                                    self.focus = true;
                                }
                            }
                        }
                        None
                    })
                    .inner
            });
        let inside = ui.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|p| popup.response.rect.contains(p))
        });
        if popup.inner.is_some() {
            self.close(row);
        }
        (popup.inner, inside)
    }
}

fn position(menu: Rect, row: Rect, screen: Rect) -> egui::Pos2 {
    let right = menu.right() + style::GAP;
    let x = if right + WIDTH <= screen.right() {
        right
    } else {
        (menu.left() - WIDTH - style::GAP).max(screen.left())
    };
    let height = 4. * (style::ROW + 2.) + 18.;
    pos2(x, (row.top() - 9.).min(screen.bottom() - height).max(screen.top()))
}

#[cfg(test)]
impl Picker {
    pub(super) fn fixture(choices: Choices) -> Self {
        Self {
            list: Some(List::Ready(choices)),
            focus: true,
            ..Self::default()
        }
    }
}

#[cfg(test)]
#[test]
fn picker_flips_and_stays_above_the_bottom_edge() {
    let screen = Rect::from_min_size(egui::Pos2::ZERO, crate::MIN_SIZE);
    let menu = Rect::from_min_size(pos2(360., 80.), vec2(268., 300.));
    let row = menu.with_min_y(345.);
    let pos = position(menu, row, screen);
    assert!(pos.x + WIDTH <= menu.left());
    assert!(pos.y + 4. * style::ROW < screen.bottom());
}
