macro_rules! title_icon {
    ($path:literal) => {
        app_assets::icon!(concat!("layout/icons-title-bar/", $path))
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
use app_window::frame;
use eframe::egui::{self, Response, Ui};

use super::Clicked;
pub(crate) use right::Updates;

fn separator(ui: &mut Ui, existing_gap: f32) {
    // Adjacent beveled faces meet halfway across the space between controls.
    ui.add_space(2. * surface::control_padding(ui) - existing_gap);
}

#[derive(Default)]
pub(super) struct TitleBar {
    left: left::Left,
    mid: mid::Wordmark,
    right: right::Right,
}

impl TitleBar {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        session: Option<&Session>,
        updates: Option<&mut Updates>,
        language: Language,
        motion: MotionPreference,
        visibility: &mut Visibility,
    ) -> Option<Response> {
        let center = ui.max_rect().center().x;
        let mut trigger = None;
        let actions = |ui: &mut egui::Ui| {
            surface::background(ui);
            if !frame::NATIVE_TITLE_BAR {
                separator(ui, theme::BUTTON_GAP);
            } else if session.is_some() {
                separator(ui, 0.);
            }
            // Reserve the right side before sizing the mode selector.
            trigger = self.right.show(ui, session, updates, language, motion, visibility);
            if session.is_some() {
                self.left.show(ui, language);
            }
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
        trigger
    }

    pub(super) fn overlays(
        &mut self,
        ui: &Ui,
        account: Option<(&Session, Response)>,
        language: Language,
        motion: MotionPreference,
        updating: bool,
        status_clicked: bool,
    ) -> Option<Clicked> {
        let clicked = account.and_then(|(session, trigger)| {
            self.right
                .avatar
                .menu(ui, &trigger, session, language, motion, updating || status_clicked)
        });
        self.mid.overlay(ui, motion, updating || self.right.avatar.is_open());
        clicked
    }
}
