mod about;
mod style;
mod voice;

use app_design::motion::MotionPreference;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::AccentChoice;
use eframe::egui::{self, Key, Pos2, Response, Sense, Ui, pos2, vec2};

use crate::ide::Clicked;

#[derive(Default)]
pub(in crate::ide::title_bar) struct Menu {
    trigger: Option<Response>,
    open: bool,
    voices: voice::Picker,
    about: Option<about::About>,
}

impl Menu {
    pub(in crate::ide::title_bar) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn button(&mut self, ui: &Ui, center: Pos2, language: Language) -> Response {
        let rect = egui::Rect::from_center_size(center, vec2(30., 26.));
        let response = ui
            .interact(rect, ui.scope_id().with("quick_menu"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            self.open = !self.open;
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.open, language.text(Text::QuickMenu))
        });
        style::highlight(ui, &response);
        if self.open {
            ui.painter()
                .hline(rect.x_range(), rect.bottom(), (2., Accent::of(ui.ctx())));
        }
        self.trigger = Some(response.clone());
        response
    }

    pub(in crate::ide::title_bar) fn overlay(
        &mut self,
        ui: &Ui,
        language: Language,
        updates: bool,
        blocked: bool,
        selected: Option<&str>,
        motion: MotionPreference,
    ) -> Option<Clicked> {
        let mut show_about = false;
        let action = self.dropdown(ui, language, updates, blocked, selected, &mut show_about);
        let refocus = show_about && self.about.is_some();
        if show_about {
            self.about.get_or_insert_with(about::About::default);
        }
        if let Some(window) = &mut self.about
            && window.show(ui.ctx(), language, motion, refocus)
        {
            self.about = None;
            ui.ctx().request_repaint();
        }
        action
    }

    fn dropdown(
        &mut self,
        ui: &Ui,
        language: Language,
        updates: bool,
        blocked: bool,
        selected: Option<&str>,
        show_about: &mut bool,
    ) -> Option<Clicked> {
        let trigger = self.trigger.take()?;
        if blocked || !app_window::frame::is_visible(ui) {
            self.open = false;
        }
        if !self.open {
            self.voices = voice::Picker::default();
            return None;
        }
        if !self.voices.is_open() && key(ui, Key::Escape) {
            trigger.request_focus();
            self.open = false;
            return None;
        }

        let ctx = ui.ctx();
        let top = ui.available_rect_before_wrap().top();
        let pos = pos2(ctx.content_rect().left() + 8., top + style::GAP);
        let panel = egui::Area::new(trigger.id.with("dropdown"))
            .fixed_pos(pos)
            .default_width(style::WIDTH)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .sense(Sense::hover())
            .show(ctx, |ui| {
                let frame = style::frame(ui);
                frame
                    .show(ui, |ui| {
                        ui.set_width(style::WIDTH - frame.total_margin().sum().x);
                        ui.spacing_mut().item_spacing.y = 2.;
                        let mut buttons = Vec::with_capacity(6);
                        let mut action = appearance(ui, language, &mut buttons);
                        ui.separator();
                        style::heading(ui, language.text(Text::LanguageAndVoice));
                        style::info(
                            ui,
                            language.text(Text::SetupLanguage),
                            language.text(Text::LanguageName),
                        );
                        let voice = self.voices.row(ui, language, selected);
                        buttons.push(voice.clone());
                        ui.separator();
                        if updates {
                            let check = style::row(ui, language.text(Text::CheckForUpdates), 32.);
                            style::refresh(ui, check.rect.left_center() + vec2(15., 0.));
                            if check.clicked() {
                                action = Some(Clicked::CheckForUpdates);
                            }
                            buttons.push(check);
                        }
                        let about = style::row(ui, &about::title(language), 32.);
                        style::info_icon(ui, about.rect.left_center() + vec2(15., 0.));
                        *show_about = about.clicked();
                        buttons.push(about);
                        if !self.voices.is_open() {
                            navigate(ui, &buttons, trigger.has_focus());
                        }
                        (action, voice)
                    })
                    .inner
            });

        let (action, voice) = panel.inner;
        let (selection, inside) = self.voices.overlay(ui, language, selected, &voice, panel.response.rect);
        if *show_about || matches!(action, Some(Clicked::CheckForUpdates)) {
            self.open = false;
            trigger.request_focus();
        } else if !trigger.clicked() && !inside && panel.response.clicked_elsewhere() {
            self.open = false;
            ctx.request_repaint();
        }
        if !self.open || action.is_some() {
            self.voices = voice::Picker::default();
        }
        action.or(selection.map(Clicked::SetVoice))
    }
}

fn appearance(ui: &mut Ui, language: Language, buttons: &mut Vec<Response>) -> Option<Clicked> {
    let theme = ui.ctx().theme();
    let key = if theme == egui::Theme::Dark {
        Text::DarkTheme
    } else {
        Text::LightTheme
    };
    style::heading(ui, language.text(Text::Appearance));
    style::info(ui, language.text(Text::SetupTheme), language.text(key));
    let current = Accent::current(ui.ctx());
    let mut action = None;
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.set_height(style::ROW);
        ui.colored_label(Palette::of(ui.ctx()).foreground, language.text(Text::AccentColor));
        ui.spacing_mut().item_spacing.x = 2.;
        ui.add_space((ui.available_width() - 104.).max(0.));
        for (choice, name) in [
            (AccentChoice::Blue, Text::AccentBlue),
            (AccentChoice::Orange, Text::AccentOrange),
            (AccentChoice::Green, Text::AccentGreen),
        ] {
            let accent = crate::accent(choice);
            let (rect, response) = ui.allocate_exact_size(vec2(30., style::ROW), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let selected = current == accent;
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, language.text(name))
            });
            let color = accent.color(theme);
            ui.painter().circle_filled(rect.center(), 10., color);
            if selected {
                style::check(ui, rect.center(), Palette::of(ui.ctx()).background);
            }
            if response.hovered() || response.has_focus() {
                ui.painter().circle_stroke(rect.center(), 12.5, (1.5, color));
            }
            if response.clicked() {
                action = Some(Clicked::SetAccent(choice));
            }
            buttons.push(response);
        }
    });
    action
}

fn key(ui: &Ui, key: Key) -> bool {
    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
}

fn navigate(ui: &Ui, buttons: &[Response], enter: bool) {
    if buttons.is_empty() {
        return;
    }
    let index = buttons.iter().position(Response::has_focus).unwrap_or_default();
    let next = if enter {
        0
    } else if key(ui, Key::ArrowDown) || key(ui, Key::ArrowRight) {
        (index + 1) % buttons.len()
    } else if key(ui, Key::ArrowUp) || key(ui, Key::ArrowLeft) {
        (index + buttons.len() - 1) % buttons.len()
    } else {
        return;
    };
    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    buttons[next].request_focus();
}

#[cfg(test)]
mod tests;
