mod about;
mod picker;
mod style;

use app_design::motion::MotionPreference;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{AccentChoice, ExplorerSide, ThemeChoice};
use eframe::egui::{self, Key, Pos2, Response, Sense, Ui, pos2, vec2};

use crate::ide::{
    Clicked,
    title_bar::{MenuSelection, surface},
};

#[derive(Default)]
pub(in crate::ide::title_bar) struct Menu {
    trigger: Option<Response>,
    open: bool,
    picker: picker::Picker,
    icons: AppearanceIcons,
    about: Option<about::About>,
}

impl Menu {
    pub(in crate::ide::title_bar) fn is_open(&self) -> bool {
        self.open
    }

    pub(in crate::ide::title_bar) fn dismiss(&mut self) {
        self.open = false;
        self.picker = Default::default();
    }

    pub(super) fn button(&mut self, ui: &Ui, center: Pos2, language: Language) -> Response {
        let response = super::tool_button(ui, center, "quick_menu");
        style::highlight(ui, &response);
        if response.clicked() {
            self.open = !self.open;
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.open, language.text(Text::QuickMenu))
        });
        if self.open {
            let rect = response.rect;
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
        selected: MenuSelection<'_>,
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
        selected: MenuSelection<'_>,
        show_about: &mut bool,
    ) -> Option<Clicked> {
        let trigger = self.trigger.take()?;
        if blocked || !app_window::frame::is_visible(ui) {
            self.open = false;
        }
        if !self.open {
            self.picker = picker::Picker::default();
            return None;
        }
        if !self.picker.is_open() && key(ui, Key::Escape) {
            surface::restore_menu_focus(&trigger);
            self.open = false;
            return None;
        }

        let ctx = ui.ctx();
        let top = ui.available_rect_before_wrap().top();
        let pos = pos2(ctx.content_rect().left() + 8., top + style::GAP);
        let mut close_by_keyboard = false;
        let mut on_close = |button: &Response| {
            if button.clicked_by(egui::PointerButton::Primary) {
                button.surrender_focus();
                trigger.surrender_focus();
            } else {
                close_by_keyboard = true;
            }
        };
        let panel = egui::Area::new(trigger.id.with("dropdown"))
            .fixed_pos(pos)
            .default_width(style::WIDTH)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .sense(Sense::hover())
            .show(ctx, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                let frame = style::frame(ui);
                frame
                    .show(ui, |ui| {
                        ui.set_width(style::WIDTH - frame.total_margin().sum().x);
                        ui.spacing_mut().item_spacing.y = 2.;
                        let mut buttons = Vec::with_capacity(11);
                        let mut action = appearance(
                            ui,
                            language,
                            selected.explorer_side,
                            &mut self.icons,
                            &mut buttons,
                            &mut on_close,
                        );
                        ui.separator();
                        style::heading(ui, language.text(Text::LanguageAndVoice));
                        let row = self.picker.rows(ui, language, selected.voice, &mut buttons);
                        ui.separator();
                        let customized = selected.panel_sizes != app_preferences::PanelSizes::default();
                        let reset = ui
                            .add_enabled_ui(customized, |ui| {
                                style::reset_sizes(
                                    ui,
                                    language.text(Text::ResetPanelSizes),
                                    &mut self.icons.reset_sizes,
                                )
                            })
                            .inner;
                        if reset.clicked() {
                            action = Some(Clicked::ResetPanelSizes);
                            on_close(&reset);
                        }
                        if reset.enabled() {
                            buttons.push(reset);
                        }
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
                        if !self.picker.is_open() {
                            navigate(ui, &buttons, trigger.has_focus());
                        }
                        (action, row)
                    })
                    .inner
            });

        let (action, row) = panel.inner;
        let (selection, inside) = self
            .picker
            .overlay(ui, language, selected.voice, &row, panel.response.rect);
        if matches!(action, Some(Clicked::ResetPanelSizes | Clicked::SetAccent(_))) {
            self.open = false;
            if close_by_keyboard {
                surface::restore_menu_focus(&trigger);
            }
        } else if *show_about || matches!(action, Some(Clicked::CheckForUpdates)) {
            self.open = false;
            surface::restore_menu_focus(&trigger);
        } else if !trigger.clicked() && !inside && panel.response.clicked_elsewhere() {
            self.open = false;
            ctx.request_repaint();
        }
        if !self.open || action.is_some() {
            self.picker = picker::Picker::default();
        }
        action.or(selection)
    }
}

#[derive(Default)]
struct AppearanceIcons {
    moon: Option<egui::TextureHandle>,
    sun: Option<egui::TextureHandle>,
    agents_left: Option<egui::TextureHandle>,
    agents_right: Option<egui::TextureHandle>,
    reset_sizes: Option<egui::TextureHandle>,
}

fn appearance(
    ui: &mut Ui,
    language: Language,
    explorer_side: ExplorerSide,
    icons: &mut AppearanceIcons,
    buttons: &mut Vec<Response>,
    mut on_close: impl FnMut(&Response),
) -> Option<Clicked> {
    let theme = ui.ctx().theme();
    let (key, next, icon, source) = match theme {
        egui::Theme::Dark => (
            Text::DarkTheme,
            ThemeChoice::Light,
            &mut icons.moon,
            title_icon!("left/moon.svg"),
        ),
        egui::Theme::Light => (
            Text::LightTheme,
            ThemeChoice::Dark,
            &mut icons.sun,
            title_icon!("left/sun.svg"),
        ),
    };
    style::heading(ui, language.text(Text::MenuAppearance));
    let button = style::value_button(ui, icon, source, language.text(Text::SetupTheme), language.text(key));
    let mut action = button.clicked().then_some(Clicked::SetTheme(next));
    buttons.push(button);
    let current = Accent::current(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.set_height(style::ROW);
        ui.colored_label(Palette::of(ui.ctx()).foreground, language.text(Text::AccentColor));
        const BUTTON: f32 = 30.;
        const GAP: f32 = 2.;
        let choices = [
            (AccentChoice::Orange, Text::AccentOrange),
            (AccentChoice::Green, Text::AccentGreen),
            (AccentChoice::Blue, Text::AccentBlue),
            (AccentChoice::Fuchsia, Text::AccentFuchsia),
        ];
        ui.spacing_mut().item_spacing.x = GAP;
        let width = BUTTON * choices.len() as f32 + GAP * (choices.len() - 1) as f32;
        ui.add_space((ui.available_width() - width - 8.).max(0.));
        for (choice, name) in choices {
            let accent = crate::app::accent(choice);
            let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, style::ROW), Sense::click());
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
                on_close(&response);
                action = Some(Clicked::SetAccent(choice));
            }
            buttons.push(response);
        }
    });

    let (value, hint, next, icon, source) = match explorer_side {
        ExplorerSide::Right => (
            Text::AgentsLeft,
            Text::MoveAgentsRight,
            ExplorerSide::Left,
            &mut icons.agents_left,
            title_icon!("left/swap-panels.svg"),
        ),
        ExplorerSide::Left => (
            Text::AgentsRight,
            Text::MoveAgentsLeft,
            ExplorerSide::Right,
            &mut icons.agents_right,
            title_icon!("left/swap-panels-reversed.svg"),
        ),
    };
    let swap = style::value_button(ui, icon, source, language.text(Text::MenuAgents), language.text(value));
    ui.ctx()
        .accesskit_node_builder(swap.id, |node| node.set_description(language.text(hint)));
    if swap.clicked() {
        if swap.clicked_by(egui::PointerButton::Primary) {
            swap.surrender_focus();
        }
        action = Some(Clicked::SetExplorerSide(next));
    }
    buttons.push(swap);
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
    surface::restore_menu_focus(&buttons[next]);
}

#[cfg(test)]
mod tests;
