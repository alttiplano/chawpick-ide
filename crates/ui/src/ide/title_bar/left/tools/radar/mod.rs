mod charts;
mod popup;
mod style;

use crate::ide::{Clicked, radar::RadarView};
use app_design::theme::Accent;
use app_i18n::{Language, Text};
use app_radar::Metric;
use eframe::egui::{self, Key, Pos2, Response, Ui, WidgetInfo};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Page {
    #[default]
    Metrics,
    Options,
}

impl Page {
    fn parent(self) -> Option<Self> {
        match self {
            Self::Metrics => None,
            Self::Options => Some(Self::Metrics),
        }
    }
}

#[derive(Default)]
pub(in crate::ide::title_bar) struct Radar {
    trigger: Option<Response>,
    open: bool,
    page: Page,
    interval: popup::Interval,
    reserved: [bool; Metric::ALL.len()],
}

impl Radar {
    pub(in crate::ide::title_bar) fn is_open(&self) -> bool {
        self.open
    }

    pub(in crate::ide::title_bar) fn dismiss(&mut self) {
        self.open = false;
        self.page = Page::Metrics;
        self.interval = Default::default();
    }

    pub(super) fn button(&mut self, ui: &Ui, center: Pos2, language: Language) -> Response {
        let response = super::tool_button(ui, center, "radar");
        if response.clicked() {
            if self.open {
                self.dismiss();
            } else {
                self.open = true;
                self.reserved.fill(false);
            }
        }
        super::highlight(ui, &response);
        response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, self.open, language.text(Text::Radar)));
        if self.open {
            ui.painter().hline(
                response.rect.x_range(),
                response.rect.bottom(),
                (2., Accent::of(ui.ctx())),
            );
        }
        self.trigger = Some(response.clone());
        response
    }

    pub(in crate::ide::title_bar) fn overlay(
        &mut self,
        ui: &Ui,
        language: Language,
        view: RadarView<'_>,
        blocked: bool,
    ) -> Option<Clicked> {
        let trigger = self.trigger.take()?;
        if !self.open {
            return None;
        }
        if blocked || !app_window::frame::is_visible(ui) {
            self.dismiss();
            ui.ctx().request_repaint();
            return None;
        }
        if !self.interval.is_open() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            if let Some(parent) = self.page.parent() {
                self.page = parent;
            } else {
                self.dismiss();
            }
            trigger.request_focus();
            ui.ctx().request_repaint();
            return None;
        }
        let (action, outside) = popup::show(ui, &trigger, language, view, self);
        if !trigger.clicked() && outside {
            self.dismiss();
            ui.ctx().request_repaint();
        }
        action
    }
}

#[cfg(test)]
mod tests;
