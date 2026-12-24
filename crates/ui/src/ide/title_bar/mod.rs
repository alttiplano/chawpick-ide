mod avatar;
mod layout;
mod notch;
mod style;
mod update;

use eframe::egui::{CursorIcon, Rect, Role, Sense, TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2};

use super::svg;
use app_design::theme::{self, Palette};
pub(super) use avatar::Avatar;
pub(super) use layout::LayoutIcons;
pub(crate) use update::Updates;

const WORDMARK: &str = include_str!("../../../../../assets/icons/brand/chawpick-txt.svg");

pub(super) fn separator(ui: &mut Ui, existing_gap: f32) {
    // The window frame and egui widgets already reserve some space on the right.
    let extra = ((ui.ctx().content_rect().width() - crate::MIN_SIZE.x) / 20.).clamp(0., 6.);
    let gap = theme::BUTTON_GAP + extra;
    ui.add_space((gap - existing_gap).max(0.));
    let center = ui.available_rect_before_wrap().right_center();
    let offset = vec2(4.0, 10.0);
    let color = Palette::of(ui.ctx()).muted.gamma_multiply(0.45);
    ui.painter()
        .line_segment([center - offset, center + offset], (1.0, color));
    ui.add_space(gap);
}

#[derive(Default)]
pub(crate) struct Wordmark {
    texture: Option<TextureHandle>,
    scale: f32,
    trigger: Option<Rect>,
    state: notch::State,
}

impl Wordmark {
    pub(crate) fn show(&mut self, ui: &mut Ui, center: f32) {
        self.trigger = None;
        let scale = ui.ctx().pixels_per_point();
        if self.scale != scale {
            self.scale = scale;
            self.texture = svg::render(WORDMARK, scale)
                .map(|image| ui.ctx().load_texture("wordmark", image, TextureOptions::LINEAR));
        }
        let Some(texture) = &self.texture else { return };
        let free = ui.available_rect_before_wrap();
        let rect = Rect::from_center_size(pos2(center, free.center().y), texture.resolution_vec2() / scale);
        if !free.contains_rect(rect.expand2(vec2(theme::BUTTON_GAP, 0.0))) {
            return;
        }
        let response = ui
            .interact(rect, ui.scope_id().with("wordmark"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            self.state.toggle_pin();
        }
        let pinned = self.state == notch::State::Pinned;
        response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), pinned, app_brand::DISPLAY_NAME));
        self.trigger = Some(rect);
        let palette = Palette::of(ui.ctx());
        let tint = if pinned || response.hovered() || response.has_focus() {
            palette.muted.lerp_to_gamma(palette.foreground, 0.8)
        } else {
            palette.muted
        };
        ui.painter()
            .image(texture.id(), rect, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), tint);
    }
}

#[cfg(test)]
#[test]
fn wordmark_renders_both_symbol_and_letters_at_display_scale() {
    let source = WORDMARK;
    for scale in [1.0, 1.5, 2.0] {
        let image = svg::render(source, scale).unwrap();
        assert_eq!(image.height(), (22.0 * scale) as usize);
        let split = (22.0 * scale) as usize;
        for range in [0..split, split..image.width()] {
            assert!(
                image
                    .pixels()
                    .chunks_exact(image.width())
                    .any(|row| row[range.clone()].iter().any(|p| p.a() > 128))
            );
        }
    }
}

#[cfg(test)]
#[test]
fn pinned_wordmark_keeps_the_hover_tint_after_pointer_exit() {
    use eframe::egui::{Event, Shape, Theme};

    for theme in [Theme::Dark, Theme::Light] {
        let window = crate::test_support::Window::new(crate::MIN_SIZE, 1.0, 1.0);
        window.set_theme(theme);
        let center = window.screen().center();
        let mut wordmark = Wordmark::default();
        let tint = |wordmark: &mut Wordmark, event| {
            let output = window.run(vec![event], |ui| wordmark.show(ui, center.x));
            let id = wordmark.texture.as_ref().unwrap().id();
            output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh.vertices[0].color),
                    _ => None,
                })
                .unwrap()
        };
        let resting = tint(&mut wordmark, Event::PointerGone);
        let hover = tint(&mut wordmark, Event::PointerMoved(center));
        assert_ne!(resting, hover);
        wordmark.state.toggle_pin();
        assert_eq!(tint(&mut wordmark, Event::PointerGone), hover);
        wordmark.state.toggle_pin();
        assert_eq!(tint(&mut wordmark, Event::PointerGone), resting);
    }
}

#[cfg(test)]
#[test]
fn theme_changes_reuse_the_mask_and_scaling_rebuilds_it() {
    use eframe::egui::Theme;
    let size = vec2(1200., 760.);
    let mut window = crate::test_support::Window::new(size, 1., 1.);
    let mut wordmark = Wordmark::default();
    let mut draw = |window: &crate::test_support::Window| {
        window.run(vec![], |ui| wordmark.show(ui, window.screen().center().x));
        wordmark.texture.as_ref().unwrap().id()
    };
    window.set_theme(Theme::Light);
    let first = draw(&window);
    window.set_theme(Theme::Dark);
    assert_eq!(first, draw(&window));
    window.resize(size, 2., 1.);
    assert_ne!(first, draw(&window));
}
