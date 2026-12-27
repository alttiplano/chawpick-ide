use super::super::icons::Size;
use super::{Action, Icons, MiniApp, app_button, style};
use app_design::components::paint_pin_icon;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, CursorIcon, FontId, Rect, Sense, Ui, Vec2, vec2};

pub(super) fn show(
    ui: &mut Ui,
    bounds: Rect,
    language: Language,
    icons: &mut Icons,
    pinned: &[MiniApp],
    focus: bool,
) -> Option<Action> {
    let palette = Palette::of(ui.ctx());
    let title = style::heading(
        ui,
        bounds.left_top() + vec2(4., 12.),
        language.text(Text::MiniAppsAll),
        15.,
    );
    let badge = Rect::from_center_size(title.right_center() + vec2(24., 0.), vec2(28., 18.));
    ui.painter().rect_filled(badge, 9., palette.control_hover);
    ui.painter().text(
        badge.center(),
        Align2::CENTER_CENTER,
        MiniApp::ALL.len().to_string(),
        FontId::proportional(12.),
        palette.foreground,
    );

    let list = bounds.with_min_y(bounds.top() + 31.);
    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
    list_ui.spacing_mut().item_spacing.y = 2.;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut list_ui, |ui| {
            let mut action = None;
            for app in MiniApp::ALL {
                let (_, row) = ui.allocate_space(vec2(ui.available_width(), 38.));
                let name = app.name(language);
                let rect = row.with_max_x(row.right() - 30.);
                if !app.available() {
                    let soon = language.text(Text::ComingSoon);
                    let label = format!("{name} · {soon}");
                    let disabled = ui.interact(row, ui.scope_id().with(app), Sense::hover());
                    disabled.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, &label));
                    icons.paint(
                        ui,
                        app,
                        Size::List,
                        Rect::from_center_size(row.left_center() + vec2(18., 0.), Vec2::splat(30.)),
                    );
                    for (text, y, size) in [(name, -8., 13.), (soon, 8., 11.)] {
                        ui.painter().with_clip_rect(row).text(
                            row.left_center() + vec2(40., y),
                            Align2::LEFT_CENTER,
                            text,
                            FontId::proportional(size),
                            palette.muted,
                        );
                    }
                    continue;
                }
                let open = app_button(ui, ui.scope_id().with(app), rect, name);
                if focus && app == MiniApp::ALL[0] {
                    open.request_focus();
                }
                if open.gained_focus() {
                    open.scroll_to_me(None);
                }
                icons.paint(
                    ui,
                    app,
                    Size::List,
                    Rect::from_center_size(rect.left_center() + vec2(18., 0.), Vec2::splat(30.)),
                );
                style::label(ui, name, rect.with_min_x(rect.left() + 40.), Align2::LEFT_CENTER, 14.);
                let pin = Rect::from_center_size(row.right_center() - vec2(15., 0.), Vec2::splat(28.));
                if pin_button(
                    ui,
                    app,
                    pin,
                    language,
                    pinned.contains(&app),
                    open.hovered() || open.has_focus(),
                ) {
                    action = Some(Action::Pin(app));
                } else if open.clicked() {
                    action = Some(Action::Open(app));
                }
            }
            action
        })
        .inner
}

fn pin_button(ui: &Ui, app: MiniApp, rect: Rect, language: Language, pinned: bool, active: bool) -> bool {
    let button = ui
        .interact(rect, ui.scope_id().with(("pin", app)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let key = if pinned { Text::MiniAppsUnpin } else { Text::MiniAppsPin };
    let label = language.text_with(key, &[("app", app.name(language))]);
    button.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, pinned, &label));
    if active || pinned || button.hovered() || button.has_focus() {
        style::highlight(ui, &button);
        let color = if pinned {
            Accent::of(ui.ctx())
        } else {
            Palette::of(ui.ctx()).muted
        };
        paint_pin_icon(ui.painter(), rect.center(), 13., color, pinned);
    }
    button.on_hover_text(label).clicked()
}
