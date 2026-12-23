mod identicon;

use app_account::{PHOTO_SIDE, Session};
use eframe::egui::{ColorImage, Image, TextureHandle, TextureOptions, Theme, Ui, Vec2};

use super::style;

const DIAMETER: f32 = 22.0;

#[derive(Default)]
pub(crate) struct Avatar {
    cached: Option<Cached>,
}

struct Cached {
    id: String,
    url: Option<String>,
    pattern: Option<(Theme, u16)>,
    texture: TextureHandle,
}

impl Avatar {
    pub(crate) fn show(&mut self, ui: &mut Ui, session: &Session) {
        self.draw(
            ui,
            session.user_id(),
            session.photo(),
            session.display_name(),
            session.username(),
        );
    }

    fn draw(&mut self, ui: &mut Ui, id: &str, photo: Option<(&str, &[u8])>, name: &str, username: &str) {
        let theme = ui.ctx().theme();
        let side = (DIAMETER * ui.pixels_per_point()).round().clamp(1., 256.) as u16;
        let pattern = photo.is_none().then_some((theme, side));
        let url = photo.map(|(url, _)| url);
        if self
            .cached
            .as_ref()
            .is_some_and(|item| item.id != id || item.url.as_deref() != url || item.pattern != pattern)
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
                url: url.map(str::to_owned),
                pattern,
                texture: ui.ctx().load_texture("account-avatar", image, TextureOptions::LINEAR),
            }
        });
        let response = ui.add(
            Image::from_texture(&cached.texture)
                .fit_to_exact_size(Vec2::splat(DIAMETER))
                .corner_radius(11)
                .alt_text(name),
        );
        if response.hovered() {
            ui.painter()
                .circle_stroke(response.rect.center(), DIAMETER / 2. + 1.5, (1.5, style::accent(theme)));
        }
        response.on_hover_ui(|ui| {
            if name != username {
                ui.strong(name);
            }
            ui.label(format!("@{username}"));
        });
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
        use crate::ide::title_bar::Wordmark;
        use crate::test_support::find;
        use app_i18n::{Language, Text};

        let mut avatar = Avatar::default();
        let mut mark = Wordmark::default();
        for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
            let window = Window::new(size, 1., 1.);
            for language in Language::ALL {
                let widgets = window.frame(vec![], |ui| {
                    app_window::frame::main_bar(ui, language, |ui| {
                        avatar.draw(ui, "demo", None, "Demo", "demo");
                        mark.show(ui, size.x / 2.);
                    });
                });
                let rect = find(&widgets, "Demo").rect;
                assert_eq!(rect.size(), Vec2::splat(DIAMETER));
                assert!(find(&widgets, app_brand::DISPLAY_NAME).rect.right() < rect.left());
                assert!(rect.right() < find(&widgets, language.text(Text::Minimize)).rect.left());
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
