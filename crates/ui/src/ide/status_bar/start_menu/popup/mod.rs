mod all;
mod tiles;

use super::{Lists, MiniApp, icons::Icons, style};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, CursorIcon, FontId, Rect, Response, Sense, Ui, vec2};

pub(super) enum Action {
    Open(MiniApp),
    Pin(MiniApp),
    Close,
    Outside,
}

pub(super) fn show(
    trigger: &Response,
    language: Language,
    icons: &mut Icons,
    lists: &Lists,
    focus_first: bool,
) -> Option<Action> {
    let ctx = &trigger.ctx;
    let screen = ctx.content_rect();
    let anchor = trigger.rect.left_top() + vec2(8., -6.);
    let available = vec2(screen.right() - anchor.x - 8., anchor.y - screen.top() - 8.);
    let size = vec2(680., 380.).min(available);
    let popup = egui::Area::new(trigger.id.with("mini_apps"))
        .fixed_pos(anchor - vec2(0., size.y))
        .default_size(size)
        .constrain(false)
        .order(egui::Order::Foreground)
        .sense(Sense::hover())
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_min_size(size);
            let bounds = Rect::from_min_size(ui.min_rect().min, size);
            style::surface(ui, bounds);
            let body = bounds.shrink(16.);
            let close = header(ui, body, language);
            let body = body.with_min_y(body.top() + 40.);
            let split = body.left() + body.width() * 0.32;
            let line = (1., Palette::of(ctx).muted.gamma_multiply(0.32));
            ui.painter().vline(split, body.y_range(), line);
            let left = body.with_max_x(split - 12.);
            let right = body.with_min_x(split + 14.);
            let all = all::show(ui, left, language, icons, &lists.pinned, focus_first);
            ui.painter().hline(right.x_range(), right.center().y, line);
            let tiles = tiles::show(ui, right, language, icons, lists);
            if close { Some(Action::Close) } else { all.or(tiles) }
        });
    if !trigger.clicked() && popup.response.clicked_elsewhere() {
        Some(Action::Outside)
    } else {
        popup.inner
    }
}

fn header(ui: &Ui, body: Rect, language: Language) -> bool {
    let center = body.left_top() + vec2(10., 12.);
    app_design::components::paint_mini_apps_icon(ui.painter(), center, Accent::of(ui.ctx()), 18.);
    style::heading(ui, center + vec2(20., 0.), language.text(Text::MiniApps), 19.);
    let esc = Rect::from_center_size(body.right_top() + vec2(-20., 12.), vec2(40., 24.));
    let button = ui
        .interact(esc, ui.scope_id().with("close"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, language.text(Text::Close)));
    let palette = Palette::of(ui.ctx());
    let p = ui.painter();
    p.rect_stroke(
        esc,
        6.,
        (1., palette.muted.gamma_multiply(0.55)),
        egui::StrokeKind::Inside,
    );
    style::highlight(ui, &button);
    p.text(
        esc.center(),
        Align2::CENTER_CENTER,
        language.text(Text::MiniAppsEscape),
        FontId::proportional(12.),
        palette.foreground,
    );
    button.clicked()
}

fn app_button(ui: &Ui, id: egui::Id, bounds: Rect, name: &str) -> Response {
    let button = ui
        .interact(bounds, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    style::highlight(ui, &button);
    button
}
