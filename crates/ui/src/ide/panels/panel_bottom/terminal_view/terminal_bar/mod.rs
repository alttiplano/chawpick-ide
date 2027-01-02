use super::{TerminalAction, TerminalView, icons::Icon, session_list, shell_picker};
use crate::ide::components::rounded_tab;
use app_design::theme::{Accent, Palette};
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
    let size = vec2(ui.available_width(), rounded_tab::HEIGHT);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_size(size);
        ui.spacing_mut().item_spacing.x = 2.;
        let row = ui.max_rect();
        let title = (!compact || !project).then(|| {
            let accent = Accent::of(ui.ctx());
            let glow = ui.painter().add(egui::Shape::Noop);
            let padding = 12.;
            ui.add_space(rounded_tab::MARGIN + padding);
            if !compact {
                let (_, rect) = ui.allocate_space(vec2(18., 16.));
                view.icons.terminal.paint(ui, rect.center(), accent);
                ui.add_space(4.);
            }
            let label = ui.label(
                egui::RichText::new(lang.text(view.icons.terminal.label))
                    .strong()
                    .color(accent),
            );
            ui.add_space(padding + rounded_tab::MARGIN);
            let tab = row
                .with_min_x(row.left() + rounded_tab::MARGIN)
                .with_max_x(label.rect.right() + padding);
            ui.painter().set(glow, rounded_tab::glow(tab, accent));
            tab
        });
        rounded_tab::paint_bar(ui.painter(), row, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Leave room for the session menu and the arrow-only shell picker at minimum width.
            let gap = if multiple && ui.available_width() < 160. {
                2.
            } else {
                4.
            };
            ui.spacing_mut().item_spacing.x = gap;
            if button(ui, lang, &mut view.icons.hide).clicked() {
                view.action = Some(TerminalAction::Hide);
            }
            if !project {
                return;
            }
            let toggle = if *expanded {
                &mut view.icons.restore
            } else {
                &mut view.icons.expand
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
                let trigger = button(ui, lang, &mut view.icons.sessions);
                if let Some(action) = view.compact.show(&trigger, egui::RectAlign::TOP_END, |ui, focus| {
                    session_list::show(
                        ui,
                        lang,
                        &view.sessions.tabs,
                        view.sessions.selected,
                        &mut view.icons.trash,
                        Some(focus),
                    )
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
            let trigger = shell_picker::trigger(ui, lang, active, available, &mut view.icons.shells);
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
            if button(ui, lang, &mut view.icons.add).clicked() {
                view.action = Some(TerminalAction::New);
            }
        });
    });
}

pub(super) fn button(ui: &mut Ui, lang: Language, icon: &mut Icon) -> Response {
    let key = icon.label;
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
    icon.paint(ui, r.rect.center(), palette.muted);
    r
}
