use super::{TerminalAction, TerminalView, session_list, shell_picker};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use eframe::egui::{self, Response, Ui, vec2};

const ICON_WIDTH: f32 = 24.;

pub(super) fn show(
    ui: &mut Ui,
    lang: Language,
    view: &mut TerminalView,
    project: bool,
    compact: bool,
    multiple: bool,
    expanded: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        if !compact || !project {
            if !compact {
                let (_, rect) = ui.allocate_space(vec2(18., 16.));
                let color = Palette::of(ui.ctx()).foreground;
                let stroke = (1.4, color);
                ui.painter()
                    .rect_stroke(rect.shrink(1.), 2., stroke, egui::StrokeKind::Inside);
                let c = rect.center();
                ui.painter()
                    .line_segment([c + vec2(-4., -2.5), c + vec2(-1.5, 0.)], stroke);
                ui.painter()
                    .line_segment([c + vec2(-1.5, 0.), c + vec2(-4., 2.5)], stroke);
                ui.painter()
                    .line_segment([c + vec2(0., 2.5), c + vec2(4., 2.5)], stroke);
                ui.add_space(4.);
            }
            ui.strong(lang.text(Text::FontTerminal));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Leave room for the session menu and the arrow-only shell picker at minimum width.
            let gap = if multiple && ui.available_width() < 160. {
                2.
            } else {
                4.
            };
            ui.spacing_mut().item_spacing.x = gap;
            if button(ui, lang, Text::HideBottomPanel).clicked() {
                view.action = Some(TerminalAction::Hide);
            }
            if !project {
                return;
            }
            let toggle = if *expanded {
                Text::TerminalRestore
            } else {
                Text::TerminalExpand
            };
            let resize = button(ui, lang, toggle);
            if resize.clicked() {
                *expanded = !*expanded;
                if resize.clicked_by(egui::PointerButton::Primary)
                    && let Some(id) = view.sessions.selected
                {
                    view.sessions.select(id);
                }
                ui.ctx().request_repaint();
            }
            let (_, divider) = ui.allocate_space(vec2(4. * gap + 1., 16.));
            let color = crate::ide::components::divider_color(ui.ctx())
                .lerp_to_gamma(Palette::of(ui.ctx()).muted.gamma_multiply(0.72), 0.5);
            ui.painter().vline(divider.center().x, divider.y_range(), (1., color));
            if compact && multiple {
                let trigger = button(ui, lang, Text::TerminalSessions);
                if let Some(action) = view.compact.show(&trigger, egui::RectAlign::TOP_END, |ui, focus| {
                    session_list::show(ui, lang, &view.sessions.tabs, view.sessions.selected, Some(focus))
                }) {
                    view.action = Some(action);
                }
            }
            let active = view
                .sessions
                .tabs
                .iter()
                .find(|tab| Some(tab.update.id) == view.sessions.selected)
                .map(|tab| tab.name.as_str());
            let available = ui.available_width() - ICON_WIDTH - ui.spacing().item_spacing.x;
            let trigger = shell_picker::trigger(ui, lang, active, available);
            if trigger.clicked() && !egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&trigger)) {
                view.action = Some(TerminalAction::Discover);
            }
            if let Some(action) = view.picker.show(&trigger, egui::RectAlign::BOTTOM_END, |ui, focus| {
                let choice = shell_picker::choices(ui, lang, &view.shells, &view.shell_paths, view.searching, focus);
                if !multiple && let Some(id) = view.sessions.selected {
                    ui.separator();
                    if ui.button(lang.text(Text::TerminalClose)).clicked() {
                        ui.close();
                        return Some(TerminalAction::Close(id));
                    }
                }
                choice
            }) {
                view.action = Some(action);
            }
            if button(ui, lang, Text::TerminalNew).clicked() {
                view.action = Some(TerminalAction::New);
            }
        });
    });
}

pub(super) fn button(ui: &mut Ui, lang: Language, key: Text) -> Response {
    let label = lang.text(key);
    let id = if key == Text::TerminalRestore {
        Text::TerminalExpand
    } else {
        key
    };
    let r = ui
        .push_id(id, |ui| {
            ui.add(egui::Button::new("").frame(false).min_size(vec2(ICON_WIDTH, 23.)))
        })
        .inner
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, r.enabled(), label));
    if r.clicked_by(egui::PointerButton::Primary) {
        r.surrender_focus();
    }
    let palette = Palette::of(ui.ctx());
    if r.hovered() {
        ui.painter().rect_filled(r.rect, 4., palette.control_hover);
    }
    if r.has_focus() {
        ui.painter()
            .rect_stroke(r.rect, 4., (1., palette.muted), egui::StrokeKind::Inside);
    }
    let ink = palette.muted;
    let c = r.rect.center();
    let line = |a, b, x, y| ui.painter().line_segment([c + vec2(a, b), c + vec2(x, y)], (1.5, ink));
    match key {
        Text::TerminalNew => {
            line(-6., 0., 6., 0.);
            line(0., -6., 0., 6.);
        }
        Text::TerminalExpand | Text::TerminalRestore => {
            let (corner, end) = if key == Text::TerminalExpand {
                (5.5, 2.)
            } else {
                (2., 5.5)
            };
            for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                let point = c + vec2(x * corner, y * corner);
                let stroke = (1.25, ink);
                ui.painter()
                    .line_segment([point, c + vec2(x * end, y * corner)], stroke);
                ui.painter()
                    .line_segment([point, c + vec2(x * corner, y * end)], stroke);
            }
        }
        Text::TerminalClose => {
            let stroke = (1.2, ink);
            let segment = |a, b, x, y| ui.painter().line_segment([c + vec2(a, b), c + vec2(x, y)], stroke);
            segment(-6., -4., 6., -4.);
            segment(-2., -4., -2., -6.);
            segment(-2., -6., 2., -6.);
            segment(2., -6., 2., -4.);
            for side in [-1., 1.] {
                segment(side * 4.5, -4., side * 3.8, 6.);
                segment(side * 1.5, -1.5, side * 1.5, 3.5);
            }
            segment(-3.8, 6., 3.8, 6.);
        }
        Text::TerminalSessions => {
            for y in [-4., 0., 4.] {
                line(-6., y, 6., y);
            }
        }
        _ => {
            line(-4., -4., 4., 4.);
            line(4., -4., -4., 4.);
        }
    }
    r
}
