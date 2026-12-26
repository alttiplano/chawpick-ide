use super::super::{SLOTS, icons::Size};
use super::{Action, Icons, Lists, app_button, style};
use app_design::components::paint_pin_icon;
use app_design::theme::Accent;
use app_i18n::{Language, Text};
use eframe::egui::{Align2, Rect, Ui, Vec2, pos2, vec2};

pub(super) fn show(ui: &Ui, bounds: Rect, language: Language, icons: &mut Icons, lists: &Lists) -> Option<Action> {
    let pinned = bounds.with_max_y(bounds.center().y - 8.);
    let recent = bounds.with_min_y(bounds.center().y + 8.);
    let accent = Accent::of(ui.ctx());
    let mut action = None;
    for (section, row, apps) in [
        (Text::MiniAppsPinned, pinned, &lists.pinned),
        (Text::MiniAppsRecent, recent, &lists.recent),
    ] {
        let center = row.left_top() + vec2(11., 12.);
        if section == Text::MiniAppsPinned {
            paint_pin_icon(ui.painter(), center, 15., accent, true);
        } else {
            style::clock(ui, center, accent);
        }
        style::heading(ui, center + vec2(17., 0.), language.text(section), 15.);
        let width = row.width() / SLOTS as f32;
        let content = row.with_min_y(row.top() + 28.);
        let side = (content.height() - 26.).min(76.).min(width - 10.).max(1.);
        for slot in 0..SLOTS {
            let center = pos2(row.left() + (slot as f32 + 0.5) * width, content.center().y);
            let tile = Rect::from_center_size(center, vec2(width - 4., content.height()));
            let image = Rect::from_center_size(center - vec2(0., 10.), Vec2::splat(side));
            if let Some(&app) = apps.get(slot) {
                let name = app.name(language);
                let button = app_button(
                    ui,
                    ui.scope_id().with((section == Text::MiniAppsPinned, app)),
                    tile,
                    name,
                );
                icons.paint(ui, app, Size::Tile, image);
                let label = Rect::from_center_size(image.center_bottom() + vec2(0., 10.), vec2(tile.width(), 20.));
                style::label(ui, name, label, Align2::CENTER_CENTER, 13.);
                if button.clicked() {
                    action = Some(Action::Open(app));
                }
            } else {
                style::placeholder(ui, image, slot - apps.len(), SLOTS - apps.len());
            }
        }
    }
    action
}
