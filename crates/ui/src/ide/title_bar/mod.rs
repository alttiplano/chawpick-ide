macro_rules! title_icon {
    ($path:literal) => {
        app_assets::icon!(concat!("layout/title-bar/", $path))
    };
}

mod icon_row;
mod left;
mod mid;
mod right;
mod surface;

use crate::ide::panels::Visibility;
use app_account::Session;
use app_design::{motion::MotionPreference, theme};
use app_i18n::Language;
use app_preferences::{Controls, Mode};
use app_window::frame;
use eframe::egui::{self, Response, Ui};

use super::{Clicked, shortcuts::tooltip as shortcut_tooltip};
pub(crate) use right::Updates;

fn separator(ui: &mut Ui, existing_gap: f32) {
    ui.add_space(2. * surface::control_padding(ui) - existing_gap);
}

#[derive(Default)]
pub(super) struct Triggers {
    pub(super) mode: Option<Mode>,
    pub(super) avatar: Option<Response>,
    pub(super) panel_left: Option<f32>,
    pub(super) settings: Option<egui::Id>,
}

pub(super) struct OverlayView<'a> {
    pub language: Language,
    pub motion: MotionPreference,
    pub menu: MenuSelection<'a>,
    pub radar: super::radar::RadarView<'a>,
}

pub(super) struct MenuSelection<'a> {
    pub panel_sizes: app_preferences::PanelSizes,
    pub voice: Option<&'a str>,
    pub explorer_side: app_preferences::ExplorerSide,
}

pub(super) struct PanelControls<'a> {
    pub mode: Mode,
    pub visibility: &'a mut Visibility,
    pub shortcuts: &'a Controls,
}

#[derive(Default)]
pub(super) struct TitleBar {
    left: left::Left,
    mid: mid::Wordmark,
    right: right::Right,
}

impl TitleBar {
    pub(super) fn radar_open(&self) -> bool {
        self.left.tools.radar.is_open()
    }

    pub(super) fn avatar_open(&self) -> bool {
        self.right.avatar.is_open()
    }

    pub(super) fn tools_open(&self) -> bool {
        self.radar_open() || self.left.tools.menu.is_open()
    }

    pub(super) fn dismiss_tools(&mut self) {
        self.left.tools.radar.dismiss();
        self.left.tools.menu.dismiss();
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        session: Option<&Session>,
        mut updates: Option<&mut Updates>,
        language: Language,
        motion: MotionPreference,
        panels: PanelControls<'_>,
    ) -> Triggers {
        let center = ui.max_rect().center().x;
        let mut triggers = Triggers::default();
        let actions = |ui: &mut egui::Ui| {
            surface::background(ui);
            if !frame::NATIVE_TITLE_BAR {
                separator(ui, theme::BUTTON_GAP);
            } else if session.is_some() {
                separator(ui, 0.);
            }
            // Reserve the right side before sizing the mode selector.
            let toggle_mode = panels.shortcuts.toggle_mode;
            let current = panels.mode;
            let mut selected = current;
            if let Some((avatar, left)) = self
                .right
                .show(ui, session, updates.as_deref_mut(), language, motion, panels)
            {
                triggers.avatar = Some(avatar);
                triggers.panel_left = Some(left);
            }
            if session.is_some()
                && let Some(tool) = self.left.show(ui, language, motion, toggle_mode, &mut selected)
            {
                if let Some(updates) = updates {
                    updates.dismiss();
                }
                if let left::Tool::Settings(id) = tool {
                    triggers.settings = Some(id);
                }
            }
            triggers.mode = (current != selected).then_some(selected);
            self.mid.show(ui, center);
        };
        if frame::NATIVE_TITLE_BAR {
            egui::Panel::top("update_action")
                .exact_size(theme::WINDOW_BAR_HEIGHT)
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions)
                });
        } else {
            frame::main_bar(ui, language, actions);
        }
        triggers
    }

    pub(super) fn overlays(
        &mut self,
        ui: &Ui,
        account: Option<(&Session, Response)>,
        updates: Option<&Updates>,
        view: OverlayView<'_>,
    ) -> Option<Clicked> {
        let OverlayView {
            language,
            motion,
            menu: selection,
            radar: readings,
        } = view;
        let blocked = updates.is_some_and(Updates::is_open) || ui.memory(|m| m.top_modal_layer().is_some());
        let menu = &mut self.left.tools.menu;
        let avatar_clicked = account.as_ref().is_some_and(|(_, trigger)| trigger.clicked());
        let radar = &mut self.left.tools.radar;
        let radar_action = radar.overlay(ui, language, readings, blocked || avatar_clicked);
        let action = menu.overlay(
            ui,
            language,
            updates.is_some(),
            blocked || avatar_clicked || radar.is_open(),
            selection,
            motion,
        );
        let clicked = account.and_then(|(session, trigger)| {
            self.right.avatar.menu(
                ui,
                &trigger,
                session,
                language,
                motion,
                blocked || radar.is_open() || menu.is_open(),
            )
        });
        self.mid.overlay(
            ui,
            motion,
            blocked || radar.is_open() || menu.is_open() || self.right.avatar.is_open(),
        );
        radar_action.or(action).or(clicked)
    }
}
