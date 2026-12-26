mod identicon;
mod menu;

use app_account::{PHOTO_SIDE, Session};
use eframe::egui::{self, ColorImage, Image, Rect, TextureHandle, TextureOptions, Theme, Ui, Vec2};

use crate::ide::title_bar::surface;

const DIAMETER: f32 = 22.0;
const BUTTON_SIZE: Vec2 = Vec2::splat(28.0);

#[derive(Default)]
pub(in crate::ide::title_bar) struct Avatar {
    cached: Option<Cached>,
    open: bool,
    fading: bool,
}

struct Cached {
    id: String,
    photo_key: Option<String>,
    pattern: Option<(Theme, u16)>,
    texture: TextureHandle,
}

impl Avatar {
    pub(super) fn show(&mut self, ui: &mut Ui, session: &Session) -> egui::Response {
        self.draw(
            ui,
            session.user_id(),
            session.photo(),
            session.display_name(),
            session.username(),
        )
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        id: &str,
        photo: Option<(&str, &[u8])>,
        name: &str,
        username: &str,
    ) -> egui::Response {
        let theme = ui.ctx().theme();
        let side = (DIAMETER * ui.pixels_per_point()).round().clamp(1., 256.) as u16;
        let pattern = photo.is_none().then_some((theme, side));
        let photo_key = photo.map(|(key, _)| key);
        if self
            .cached
            .as_ref()
            .is_some_and(|item| item.id != id || item.photo_key.as_deref() != photo_key || item.pattern != pattern)
        {
            self.cached = None;
        }
        let cached = self.cached.get_or_insert_with(|| {
            let image = match photo {
                Some((_, rgba)) => ColorImage::from_rgba_unmultiplied([PHOTO_SIDE; 2], rgba),
                None => identicon::render(id, theme, side),
            };
            Cached {
                id: id.to_owned(),
                photo_key: photo_key.map(str::to_owned),
                pattern,
                texture: ui.ctx().load_texture("account-avatar", image, TextureOptions::LINEAR),
            }
        });
        let (id, rect) = ui.allocate_space(BUTTON_SIZE);
        let center = rect.center();
        let width = BUTTON_SIZE.x + 2. * surface::control_padding(ui);
        let hit = Rect::from_center_size(center, egui::vec2(width - surface::CONTROL_GAP, BUTTON_SIZE.y));
        let response = ui
            .interact(hit, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if !app_window::frame::NATIVE_TITLE_BAR {
            let x = hit.right() + surface::control_padding(ui) * 0.5;
            surface::window_divider(ui, egui::pos2(x, center.y));
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if response.clicked() {
            self.open = !self.open;
        }
        Image::from_texture(&cached.texture)
            .corner_radius(11)
            .paint_at(ui, Rect::from_center_size(center, Vec2::splat(DIAMETER)));
        if self.open || surface::menu_focus_visible(&response) || response.hovered() {
            ui.painter().circle_stroke(
                center,
                DIAMETER / 2. + 1.5,
                (1.5, app_design::theme::Accent::of(ui.ctx())),
            );
        }
        if self.is_open() {
            return response;
        }
        response.on_hover_ui(|ui| {
            if name != username {
                ui.strong(name);
            }
            ui.label(format!("@{username}"));
        })
    }

    pub(in crate::ide::title_bar) fn is_open(&self) -> bool {
        self.open || self.fading
    }
}

#[cfg(test)]
mod tests;
