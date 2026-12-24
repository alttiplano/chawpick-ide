use app_design::theme::{self, Palette};
use eframe::egui::{self, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2, vec2};

use super::{surface, svg};

const LEFT_ICONS: [&str; 3] = [
    include_str!("../../../../../assets/icons/layout/top/left/upload.svg"),
    include_str!("../../../../../assets/icons/layout/top/left/settings.svg"),
    include_str!("../../../../../assets/icons/layout/top/left/menu.svg"),
];
const RIGHT_ICONS: [&str; 3] = [
    include_str!("../../../../../assets/icons/layout/top/right/panel-left.svg"),
    include_str!("../../../../../assets/icons/layout/top/right/panel-bottom.svg"),
    include_str!("../../../../../assets/icons/layout/top/right/panel-right.svg"),
];
const SIDE: f32 = 16.0;
const TOOL_GAP: f32 = 20.0;

#[derive(Default)]
pub(in crate::ide) struct LayoutIcons {
    left: [Option<TextureHandle>; LEFT_ICONS.len()],
    right: [Option<TextureHandle>; RIGHT_ICONS.len()],
    pixels: u32,
}

impl LayoutIcons {
    pub(in crate::ide) fn show(&mut self, ui: &mut Ui) -> Pos2 {
        let pixels = (SIDE * ui.pixels_per_point()).round().max(1.) as u32;
        if pixels != self.pixels {
            self.pixels = pixels;
            let load = |source: &str| {
                svg::render(source, pixels as f32 / SIDE)
                    .map(|image| ui.ctx().load_texture("layout-icon", image, TextureOptions::LINEAR))
            };
            self.left = LEFT_ICONS.map(load);
            self.right = RIGHT_ICONS.map(load);
        }

        // Keep the wordmark centered at the minimum window width.
        let gap = (ui.ctx().content_rect().width() - crate::MIN_SIZE.x)
            .mul_add(0.1, 4.)
            .clamp(4., 10.);
        let free = ui.available_rect_before_wrap();
        let width = SIDE * 3. + gap * 2.;
        let pitch = (width + 2. * surface::control_padding(ui)) / self.right.len() as f32;
        let first_panel = free.right_center() - vec2(width / 2. + pitch, 0.);
        for index in 0..self.right.len() {
            surface::control(ui, first_panel + vec2(index as f32 * pitch, 0.), pitch);
        }
        paint_row(ui, &self.right, first_panel, pitch - SIDE);
        ui.add_space(width);

        let first_tool = free.left_center() + vec2(theme::FRAME_MARGIN, 0.);
        paint_row(ui, &self.left, first_tool, TOOL_GAP)
    }
}

fn paint_row(ui: &Ui, icons: &[Option<TextureHandle>], first: Pos2, gap: f32) -> Pos2 {
    let palette = Palette::of(ui.ctx());
    let tint = palette.muted.lerp_to_gamma(palette.foreground, 0.48);
    let uv = Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.));
    let mut center = first;
    for texture in icons {
        if let Some(texture) = texture {
            let rect = Rect::from_center_size(center, Vec2::splat(SIDE));
            ui.painter().image(texture.id(), rect, uv, tint);
        }
        center.x += SIDE + gap;
    }
    center - vec2(SIDE / 2. + gap, 0.)
}

#[cfg(test)]
#[test]
fn layout_icons_match_the_visible_panels() {
    for scale in [1., 1.5, 2.] {
        let [left, bottom, right] = RIGHT_ICONS.map(|source| svg::render(source, scale).unwrap());
        let alpha =
            |image: &eframe::egui::ColorImage, x: f32, y: f32| image[((x * scale) as usize, (y * scale) as usize)].a();
        assert!(alpha(&left, 3., 8.) > 200 && alpha(&left, 12., 8.) < 20);
        assert!(alpha(&right, 12., 8.) > 200 && alpha(&right, 3., 8.) < 20);
        assert!(alpha(&bottom, 8., 11.) > 50 && alpha(&bottom, 8., 13.) < 20);
    }
}

#[cfg(test)]
#[test]
fn left_icons_preserve_the_arrow_baseline_gear_cutout_and_menu_bars() {
    for scale in [1., 1.5, 2.] {
        let [upload, settings, menu] = LEFT_ICONS.map(|source| svg::render(source, scale).unwrap());
        let column = |image: &egui::ColorImage, y: f32| image[(image.width() / 2, (y * scale) as usize)].a();
        assert!(column(&upload, 5.) > 200 && column(&upload, 11.) < 20 && column(&upload, 14.) > 200);
        assert!(column(&settings, 3.) > 200 && column(&settings, 8.) < 20);
        let bars = (0..menu.height())
            .map(|y| menu[(menu.width() / 2, y)].a() > 40)
            .collect::<Vec<_>>();
        assert_eq!(bars.windows(2).filter(|pair| pair == &[false, true]).count(), 3);
    }
}

#[cfg(all(test, not(target_os = "macos")))]
#[test]
fn tools_stay_on_the_left_when_resizing_the_title_bar() {
    let mut window = crate::test_support::Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut layout = LayoutIcons::default();
    for (size, scale) in [
        (crate::INITIAL_SIZE, 1.),
        (crate::MIN_SIZE, 1.5),
        (crate::INITIAL_SIZE, 2.),
    ] {
        window.resize(size * scale, scale, 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            window.set_theme(theme);
            let out = window.run(vec![], |ui| {
                app_window::frame::main_bar(ui, app_i18n::Language::English, |ui| {
                    layout.show(ui);
                });
            });
            let mut previous = None;
            for icon in &layout.left {
                let id = icon.as_ref().unwrap().id();
                let rect = out
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.calc_bounds()),
                        _ => None,
                    })
                    .unwrap();
                if let Some(right) = previous {
                    assert_eq!(rect.left() - right, TOOL_GAP);
                }
                assert!(rect.left() > 0. && rect.right() < size.x / 2.);
                assert_eq!(rect.center().y, app_window::frame::BAR_HEIGHT / 2.);
                previous = Some(rect.right());
            }
        }
    }
}
