use super::{
    Clicked, navigate,
    options::{row, seconds},
    radar,
};
use app_design::theme::Accent;
use app_i18n::Language;
use app_preferences::{RadarInterval, RadarPreferences};
use eframe::egui::{self, Key, Rect, Response, Sense, Shape, Ui, WidgetInfo, pos2, vec2};
use std::time::Duration;

const WIDTH: f32 = 120.;
const HOVER_DELAY: f64 = 0.18;
const LEAVE_DELAY: f64 = 0.2;

#[derive(Default)]
pub(in super::super) struct Interval {
    open: bool,
    keyboard: bool,
    dismissed: bool,
    open_at: Option<f64>,
    close_at: Option<f64>,
}

impl Interval {
    pub(in super::super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn show(
        &mut self,
        ui: &Ui,
        language: Language,
        preferences: &RadarPreferences,
        trigger: &Response,
        menu: Rect,
    ) -> (Option<Clicked>, bool) {
        let key = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let now = ui.input(|i| i.time);
        if !trigger.hovered() {
            self.open_at = None;
            self.dismissed = false;
        }
        if self.open && (key(Key::Escape) || key(Key::ArrowLeft)) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            trigger.request_focus();
            *self = Self {
                dismissed: true,
                ..Self::default()
            };
            ui.ctx().request_repaint();
            return (None, false);
        }
        let activate = trigger.clicked() || (trigger.has_focus() && key(Key::ArrowRight));
        if activate {
            self.open = true;
            self.keyboard = !trigger.clicked_by(egui::PointerButton::Primary);
        } else if !self.open && trigger.hovered() && !self.dismissed {
            self.open = due(ui, now, *self.open_at.get_or_insert(now + HOVER_DELAY));
        }
        if !self.open {
            return (None, false);
        }

        let popup = egui::Area::new(trigger.id.with("intervals"))
            .fixed_pos(pos2(menu.right() + 4., trigger.rect.top() - 6.))
            .default_width(WIDTH)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .sense(Sense::hover())
            .show(ui.ctx(), |ui| {
                radar::frame(ui)
                    .show(ui, |ui| choices(ui, language, preferences, activate))
                    .inner
            });
        let inside = self.track_pointer(ui, trigger.rect, popup.response.rect, now);
        (popup.inner, inside)
    }

    fn track_pointer(&mut self, ui: &Ui, trigger: Rect, rect: Rect, now: f64) -> bool {
        // Keep the gap traversable even when the pointer stops between panels.
        let bridge = trigger.with_max_x(rect.left());
        let (pointer, moved, navigating) = ui.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.delta() != egui::Vec2::ZERO,
                [Key::Tab, Key::ArrowDown, Key::ArrowUp, Key::Enter, Key::Space]
                    .iter()
                    .any(|&k| i.key_pressed(k)),
            )
        });
        let inside = pointer.is_some_and(|p| rect.contains(p));
        if navigating {
            self.keyboard = true;
        } else if moved {
            self.keyboard = false;
        }
        if self.keyboard || inside || pointer.is_some_and(|p| bridge.contains(p)) {
            self.close_at = None;
        } else if due(ui, now, *self.close_at.get_or_insert(now + LEAVE_DELAY)) {
            *self = Self::default();
            ui.ctx().request_repaint();
        }
        inside
    }
}

fn due(ui: &Ui, now: f64, deadline: f64) -> bool {
    if now >= deadline {
        return true;
    }
    ui.ctx().request_repaint_after(Duration::from_secs_f64(deadline - now));
    false
}

fn choices(ui: &mut Ui, language: Language, preferences: &RadarPreferences, activate: bool) -> Option<Clicked> {
    ui.set_width(WIDTH - 2.);
    ui.spacing_mut().item_spacing.y = 0.;
    ui.add_space(4.);
    let mut change = None;
    let buttons = RadarInterval::ALL.map(|choice| {
        let label = seconds(language, choice);
        let selected = preferences.interval == choice;
        let response = row(ui, &label, false);
        response.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, selected, &label));
        if selected {
            let c = response.rect.right_center() - vec2(20., 0.);
            ui.painter().add(Shape::line(
                vec![c + vec2(-6., 0.), c + vec2(-2., 4.), c + vec2(6., -5.)],
                (2., Accent::of(ui.ctx())),
            ));
        }
        if response.clicked() && !selected {
            change = Some(Clicked::SetRadar(RadarPreferences {
                interval: choice,
                ..preferences.clone()
            }));
        }
        response
    });

    ui.add_space(4.);
    navigate(ui, &buttons, activate);
    change
}
