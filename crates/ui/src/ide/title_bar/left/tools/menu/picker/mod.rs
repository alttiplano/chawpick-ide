use std::time::Duration;

use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_voice::InstalledList as List;
use eframe::egui::{self, Align2, Key, Rect, Response, Sense, Ui, pos2, vec2};

use super::{key, navigate, style};
use crate::ide::{Clicked, title_bar::surface};

const WIDTH: f32 = 184.;
const HOVER_DELAY: f64 = 0.18;
const LEAVE_DELAY: f64 = 0.2;

fn start(ctx: &egui::Context, language: Language) -> List {
    let ctx = ctx.clone();
    List::start(language, move || ctx.request_repaint())
}

#[derive(Default)]
pub(super) struct Picker {
    content: Option<Content>,
    language: Trigger,
    voice: Trigger,
    pointer_active: bool,
    leave_at: Option<f64>,
    focus: bool,
}

enum Content {
    Languages,
    Voices(List),
}

#[derive(Default)]
struct Trigger {
    hover_since: Option<f64>,
    dismissed: bool,
}

impl Trigger {
    fn row(&mut self, ui: &mut Ui, label: &str, name: &str, open: bool) -> (Response, bool, bool) {
        let response = style::row(ui, label, 8.);
        let end = response.rect.right_center() - vec2(14., 0.);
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
        let show = !open && (activate || self.hover_ready(ui, &response));
        (response, show, activate)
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
}

impl Picker {
    pub(super) fn is_open(&self) -> bool {
        self.content.is_some()
    }

    pub(super) fn rows(
        &mut self,
        ui: &mut Ui,
        language: Language,
        selected: Option<&str>,
        buttons: &mut Vec<Response>,
    ) -> Response {
        let (languages, show_languages, focus_language) = self.language.row(
            ui,
            language.text(Text::SetupLanguage),
            language.text(Text::LanguageName),
            matches!(self.content, Some(Content::Languages)),
        );
        let name = selected
            .and_then(app_voice::find)
            .filter(|v| v.speaks(language))
            .map_or(language.text(Text::VoiceNone), |v| v.name);
        let (voices, show_voices, focus_voice) = self.voice.row(
            ui,
            language.text(Text::Voice),
            name,
            matches!(self.content, Some(Content::Voices(_))),
        );
        if show_languages {
            app_settings::prepare_language_font(ui.ctx());
            self.content = Some(Content::Languages);
            self.focus = focus_language;
        } else if show_voices {
            self.content = Some(Content::Voices(start(ui.ctx(), language)));
            self.focus = focus_voice;
        }
        if show_languages || show_voices {
            self.pointer_active = false;
            self.leave_at = None;
        }
        let anchor = if matches!(self.content, Some(Content::Languages)) {
            &languages
        } else {
            &voices
        }
        .clone();
        buttons.extend([languages, voices]);
        anchor
    }

    fn close(&mut self, row: &Response) {
        let language = matches!(self.content, Some(Content::Languages));
        *self = Self::default();
        if language {
            self.language.dismissed = true;
        } else {
            self.voice.dismissed = true;
        }
        surface::restore_menu_focus(row);
        row.ctx.request_repaint();
    }

    pub(super) fn overlay(
        &mut self,
        ui: &Ui,
        language: Language,
        selected: Option<&str>,
        row: &Response,
        menu: Rect,
    ) -> (Option<Clicked>, bool) {
        let Some(content) = &mut self.content else {
            return (None, false);
        };
        if key(ui, Key::Escape) || key(ui, Key::ArrowLeft) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            self.close(row);
            return (None, false);
        }
        let keyboard = ui.input(|i| {
            [
                Key::Tab,
                Key::ArrowDown,
                Key::ArrowUp,
                Key::ArrowRight,
                Key::Enter,
                Key::Space,
            ]
            .iter()
            .any(|&key| i.key_pressed(key))
        });

        let screen = ui.ctx().content_rect();
        let pos = position(menu, row.rect, screen);
        let popup = egui::Area::new(row.id.with("choices"))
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
                        match content {
                            Content::Languages => languages(ui, language, std::mem::take(&mut self.focus)),
                            Content::Voices(list) => voices(ui, language, selected, list, &mut self.focus),
                        }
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
        } else {
            self.track_pointer(ui, row.rect, popup.response.rect, keyboard);
        }
        (popup.inner, inside)
    }

    fn track_pointer(&mut self, ui: &Ui, row: Rect, popup: Rect, keyboard: bool) {
        let (now, pointer) = ui.input(|i| (i.time, i.pointer.hover_pos()));
        // Keep the gap between the row and the submenu traversable in either direction.
        let bridge = row
            .with_min_x(row.left().min(popup.right()))
            .with_max_x(row.right().max(popup.left()));
        if keyboard {
            self.pointer_active = false;
            self.leave_at = None;
        } else if pointer.is_some_and(|pos| bridge.contains(pos) || popup.contains(pos)) {
            self.pointer_active = true;
            self.leave_at = None;
        } else if self.pointer_active {
            let deadline = *self.leave_at.get_or_insert(now + LEAVE_DELAY);
            if now >= deadline {
                *self = Self::default();
                ui.ctx().request_repaint();
            } else {
                ui.ctx().request_repaint_after(Duration::from_secs_f64(deadline - now));
            }
        }
    }
}

fn languages(ui: &mut Ui, current: Language, focus: bool) -> Option<Clicked> {
    let mut action = None;
    let buttons = Language::ALL.map(|language| {
        let name = app_settings::language_name(ui.ctx(), current, language);
        let button = style::row(ui, name, 32.);
        if current == language {
            style::check(ui, button.rect.left_center() + vec2(15., 0.), Accent::of(ui.ctx()));
        }
        if button.clicked() {
            action = Some(Clicked::SetLanguage(language));
        }
        button
    });
    navigate(ui, &buttons, focus);
    action
}

fn voices(
    ui: &mut Ui,
    language: Language,
    selected: Option<&str>,
    list: &mut List,
    focus: &mut bool,
) -> Option<Clicked> {
    list.poll();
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
                    style::check(ui, button.rect.left_center() + vec2(15., 0.), Accent::of(ui.ctx()));
                }
                if button.clicked() {
                    return Some(Clicked::SetVoice(voice.id));
                }
                buttons.push(button);
            }
            navigate(ui, &buttons, std::mem::take(focus));
        }
        List::Ready(Err(_)) => {
            ui.label(language.text(Text::VoiceReadError));
            let retry = style::row(ui, language.text(Text::TryAgain), 8.);
            if std::mem::take(focus) {
                retry.request_focus();
            }
            if retry.clicked() {
                *list = start(ui.ctx(), language);
                *focus = true;
            }
        }
    }
    None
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
    pub(super) fn fixture(choices: app_voice::InstalledChoices) -> Self {
        Self {
            content: Some(Content::Voices(List::Ready(choices))),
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

#[cfg(test)]
#[test]
fn pointer_exit_waits_200_ms_and_reentry_cancels_the_deadline() {
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;
    let window = Window::new(crate::MIN_SIZE, 1., 1.);
    let mut picker = Picker::fixture(Ok(vec![app_voice::find("en-2").unwrap()]));
    let menu = Rect::from_min_size(pos2(8., 36.), vec2(style::WIDTH, 280.));
    let row = Rect::from_min_size(pos2(17., 200.), vec2(250., 32.));
    let mut draw = |time, events| {
        let output = window.run_at(time, events, |ui| {
            let trigger = ui.interact(row, ui.scope_id().with("voice"), Sense::click());
            picker.overlay(ui, Language::English, None, &trigger, menu);
        });
        (picker.is_open(), output)
    };
    let outside = pos2(120., 110.);
    draw(0., pointer(row.center(), None));
    let (_, out) = draw(0.1, vec![]);
    let voice = find(&out.widgets, "Marlon").rect.center();
    assert!(draw(0.11, pointer(row.right_center() + vec2(8., 0.), None)).0);
    assert!(draw(0.12, pointer(voice, None)).0);
    assert!(draw(0.13, press(Key::ArrowDown)).0);
    assert!(draw(0.14, pointer(outside, None)).0);
    assert!(draw(0.15, pointer(row.center(), None)).0);
    assert!(draw(1., pointer(outside, None)).0);
    assert!(draw(1.199, pointer(voice, None)).0);
    assert!(draw(1.3, vec![]).0);
    assert!(draw(2., pointer(outside, None)).0);
    assert!(draw(2.199, vec![]).0);
    assert!(!draw(2.2, vec![]).0);
}
