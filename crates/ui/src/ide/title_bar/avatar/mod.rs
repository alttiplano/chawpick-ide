mod identicon;
mod menu;

use app_account::{PHOTO_SIDE, Session};
use app_design::theme::{BUTTON_RADIUS, Palette};
use eframe::egui::{self, ColorImage, Image, Rect, TextureHandle, TextureOptions, Theme, Ui, Vec2, vec2};

use super::style;

const DIAMETER: f32 = 22.0;
const BUTTON_SIZE: Vec2 = vec2(46.0, 28.0);

#[derive(Default)]
pub(crate) struct Avatar {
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
    pub(crate) fn show(&mut self, ui: &mut Ui, session: &Session) -> egui::Response {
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
        let (rect, response) = ui.allocate_exact_size(BUTTON_SIZE, egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if response.clicked() {
            self.open = !self.open;
        }
        let palette = Palette::of(ui.ctx());
        let highlighted = response.hovered() || response.has_focus();
        if highlighted {
            ui.painter().rect_filled(rect, BUTTON_RADIUS, palette.control_hover);
        }
        let center = rect.left_center() + vec2(BUTTON_SIZE.y / 2., 0.);
        Image::from_texture(&cached.texture)
            .corner_radius(11)
            .paint_at(ui, Rect::from_center_size(center, Vec2::splat(DIAMETER)));
        if self.open {
            ui.painter()
                .circle_stroke(center, DIAMETER / 2. + 1.5, (1.5, style::accent(theme)));
        }
        let arrow = rect.right_center() - vec2(10., 0.);
        let color = if highlighted || self.open {
            palette.foreground
        } else {
            palette.muted
        };
        ui.painter().add(egui::Shape::line(
            vec![arrow + vec2(-4., -2.), arrow + vec2(0., 2.), arrow + vec2(4., -2.)],
            (1.5, color),
        ));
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

    pub(in crate::ide) fn is_open(&self) -> bool {
        self.open || self.fading
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;
    use eframe::egui::{Align, Layout};

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn avatar_fits_between_wordmark_and_window_controls() {
        use crate::ide::title_bar::{Wordmark, window_controls_separator};
        use crate::test_support::find;
        use app_i18n::{Language, Text};

        let mut avatar = Avatar::default();
        let mut mark = Wordmark::default();
        for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
            let window = Window::new(size, 1., 1.);
            for language in Language::ALL {
                let widgets = window.frame(vec![], |ui| {
                    app_window::frame::main_bar(ui, language, |ui| {
                        window_controls_separator(ui);
                        avatar.draw(ui, "demo", None, "Demo", "demo");
                        mark.show(ui, size.x / 2.);
                    });
                });
                let rect = find(&widgets, "Demo").rect;
                assert_eq!(rect.size(), BUTTON_SIZE);
                assert!(find(&widgets, app_brand::DISPLAY_NAME).rect.right() < rect.left());
                let gap = find(&widgets, language.text(Text::Minimize)).rect.left() - rect.right();
                assert!(gap >= 2.0 * app_design::theme::BUTTON_GAP);
            }
        }
    }

    #[test]
    fn texture_follows_the_account_photo_theme_and_scale() {
        let mut window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut avatar = Avatar::default();
        let rgba = vec![255; PHOTO_SIDE * PHOTO_SIDE * 4];
        let mut draw = |window: &Window, id: &str, url: Option<&str>| {
            window.frame(vec![], |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    avatar.draw(ui, id, url.map(|s| (s, rgba.as_slice())), "Demo", "demo");
                });
            });
            avatar.cached.as_ref().unwrap().texture.id()
        };
        window.set_theme(Theme::Dark);
        let dots = draw(&window, "a", None);
        assert_eq!(draw(&window, "a", None), dots);
        window.set_theme(Theme::Light);
        let light = draw(&window, "a", None);
        assert_ne!(dots, light);
        window.resize(crate::INITIAL_SIZE * 1.5, 1.5, 1.);
        let scaled = draw(&window, "a", None);
        assert_ne!(light, scaled);
        let first = draw(&window, "a", Some("one"));
        assert_ne!(scaled, first);
        window.set_theme(Theme::Dark);
        assert_eq!(draw(&window, "a", Some("one")), first);
        let replaced = draw(&window, "a", Some("two"));
        assert_ne!(replaced, first);
        let removed = draw(&window, "a", None);
        assert_ne!(removed, replaced);
        assert_ne!(draw(&window, "b", None), removed);
    }
}
