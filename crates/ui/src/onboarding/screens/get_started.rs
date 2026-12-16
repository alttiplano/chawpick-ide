use std::sync::mpsc::{self, Receiver};

use app_i18n::{Language, Text};
use eframe::egui::{
    self, Color32, ColorImage, FontId, Key, Rect, Role, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Theme, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::super::{flow::Step, widgets::navigation};
use crate::theme::{self, Palette};

const DAWN: &[u8] = include_bytes!("../../../../../assets/images/get-started/dawn.png");
const DUSK: &[u8] = include_bytes!("../../../../../assets/images/get-started/dusk.png");
const MODELS: &[u8] = include_bytes!("../../../../../assets/images/get-started/models.png");

pub struct Artwork {
    theme: Theme,
    pending: Receiver<(ColorImage, ColorImage)>,
    textures: Option<(TextureHandle, TextureHandle)>,
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = eframe::icon_data::from_png_bytes(bytes).ok()?;
    let size = [image.width as usize, image.height as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &image.rgba))
}

impl Artwork {
    fn load(ctx: egui::Context, theme: Theme) -> Self {
        let (tx, pending) = mpsc::channel();
        // The controls stay usable even if the optional artwork cannot load.
        let _ = std::thread::Builder::new().name("start-art".into()).spawn(move || {
            let sky = if theme == Theme::Dark { DUSK } else { DAWN };
            if let Some(images) = decode(sky).zip(decode(MODELS))
                && tx.send(images).is_ok()
            {
                ctx.request_repaint();
            }
        });
        Self {
            theme,
            pending,
            textures: None,
        }
    }

    fn paint(&mut self, ui: &Ui, frame: Rect) {
        if self.textures.is_none()
            && let Ok((sky, models)) = self.pending.try_recv()
        {
            self.textures = Some((
                ui.ctx().load_texture("horizon", sky, TextureOptions::LINEAR),
                ui.ctx().load_texture(
                    "models",
                    models,
                    TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
                ),
            ));
        }
        let Some((sky, models)) = &self.textures else { return };
        // Crop the sides on tall windows. Keep the sun and water in view on wide ones.
        let width = (frame.aspect_ratio() / sky.aspect_ratio()).min(1.0);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(width, 1.0));
        ui.painter().image(sky.id(), frame, uv, Color32::WHITE);
        let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.6);
        if scale < 0.36 {
            return;
        }
        for (index, &(x, y, side, angle)) in LOGOS.iter().enumerate() {
            let cell = pos2((index % 4) as f32, (index / 4) as f32) * 0.25;
            let uv = Rect::from_min_size(cell, Vec2::splat(0.25));
            let size = Vec2::splat(side * scale * 4.0 / 3.0);
            let rect = Rect::from_center_size(frame.lerp_inside(vec2(x, y)), size);
            egui::Image::new((models.id(), size))
                .uv(uv)
                .rotate(angle, Vec2::splat(0.5))
                .paint_at(ui, rect);
        }
    }
}

// Normalized center, tile width at 1152 points and tilt in radians. See scripts/model-logos.py.
#[rustfmt::skip]
const LOGOS: [(f32, f32, f32, f32); 13] = [
    (0.160, 0.205, 73.0, -0.12),
    (0.386, 0.108, 40.0,  0.09),
    (0.625, 0.217, 47.0, -0.08),
    (0.810, 0.147, 68.0,  0.12),
    (0.068, 0.485, 54.0,  0.14),
    (0.910, 0.402, 61.0, -0.10),
    (0.284, 0.703, 51.0,  0.08),
    (0.842, 0.667, 45.0,  0.10),
    (0.125, 0.855, 64.0, -0.09),
    (0.671, 0.816, 53.0, -0.12),
    (0.918, 0.889, 49.0,  0.08),
    (0.374, 0.888, 39.0, -0.08),
    (0.740, 0.538, 38.0,  0.09),
];

pub fn show(
    ui: &mut Ui,
    frame: Rect,
    bar: Rect,
    language: Language,
    palette: &Palette,
    artwork: &mut Option<Artwork>,
) -> Option<Step> {
    let theme = ui.ctx().theme();
    if artwork.as_ref().is_some_and(|art| art.theme != theme) {
        *artwork = None;
    }
    artwork
        .get_or_insert_with(|| Artwork::load(ui.ctx().clone(), theme))
        .paint(ui, frame);

    let compact = frame.height() < 140.0 || frame.width() < 260.0;
    let center = if compact {
        frame.center()
    } else {
        let heading = frame.lerp_inside(vec2(0.5, 0.392));
        headline(ui, frame, heading, language, palette);
        heading + vec2(0.0, (frame.height() * 0.135).clamp(48.0, 115.0))
    };
    let start = start_button(ui, frame, center, language, palette);
    let back_area = bar.translate(vec2(
        theme::RESIZE_EDGE,
        navigation::HEIGHT - (bar.height() + theme::BUTTON_HEIGHT) / 2.0,
    ));
    let back = bar.width() >= 260.0 && navigation::back_button(ui, back_area, palette, language).clicked();
    if back || ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        Some(Step::Back)
    } else if start {
        Some(Step::Continue)
    } else {
        None
    }
}

fn headline(ui: &mut Ui, frame: Rect, center: egui::Pos2, language: Language, palette: &Palette) {
    let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5);
    let font = FontId::proportional((theme::START_TITLE_SIZE * scale).max(18.0));
    let title = language.text(Text::StartHeadline);
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), font, palette.foreground);
    if let Some(comma) = title.find(',') {
        let mut tail = job.sections[0].clone();
        job.sections[0].byte_range.end = egui::text::ByteIndex(comma + 1);
        tail.byte_range.start = egui::text::ByteIndex(comma + 1);
        tail.format.italics = true;
        job.sections.push(tail);
    }
    let text = ui.painter().layout_job(job);
    let bounds = Rect::from_center_size(center, text.size());
    ui.interact(bounds, ui.scope_id().with("start_title"), Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    ui.painter().galley(bounds.min, text, palette.foreground);
}

fn start_button(ui: &mut Ui, frame: Rect, center: egui::Pos2, language: Language, palette: &Palette) -> bool {
    let label = language.text(Text::GetStarted);
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(theme::TEXT_SIZE + 1.0),
        palette.background,
    );
    let size = vec2(
        (text.size().x + 74.0).max(146.0).min(frame.width() - 12.0),
        theme::START_HEIGHT,
    );
    let button = Rect::from_center_size(center, size);
    let enter = navigation::enter_pressed(ui, None);
    let start = ui
        .interact(button, ui.scope_id().with("get_started"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    start.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let start = start.on_hover_text(language.text(Text::OpensBrowser));
    let fill = if start.hovered() || start.is_pointer_button_down_on() {
        palette.hover
    } else {
        palette.foreground
    };
    let painter = ui.painter();
    painter.rect_filled(button, size.y / 2.0, fill);
    if start.has_focus() {
        painter.rect_stroke(
            button.expand(theme::FOCUS_RING_OFFSET),
            size.y,
            Stroke::new(theme::FOCUS_RING, palette.foreground),
            StrokeKind::Outside,
        );
    }
    let left = center - vec2((text.size().x + 24.0) / 2.0, text.size().y / 2.0);
    let tip = pos2(left.x + text.size().x + 24.0, center.y);
    painter.galley(left, text, palette.background);
    let stroke = Stroke::new(theme::BUTTON_ICON_STROKE, palette.background);
    for offset in [vec2(-12.0, 0.0), vec2(-5.0, -5.0), vec2(-5.0, 5.0)] {
        painter.line_segment([tip + offset, tip], stroke);
    }

    start.clicked() || enter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settled_artwork_stays_idle_and_resize_reuses_both_textures() {
        use crate::test_support::Window;
        use std::time::Duration;

        let mut window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        window.set_theme(Theme::Dark);
        let (tx, pending) = mpsc::channel();
        tx.send((decode(DUSK).unwrap(), decode(MODELS).unwrap())).unwrap();
        let mut art = Some(Artwork {
            theme: Theme::Dark,
            pending,
            textures: None,
        });
        let draw = |window: &Window, time, art: &mut Option<Artwork>| {
            window.run_at(time, Vec::new(), |ui| {
                let frame = ui.max_rect();
                let bar = frame.with_max_y(theme::WINDOW_BAR_HEIGHT);
                let palette = Palette::of(ui.ctx());
                show(ui, frame.with_min_y(bar.bottom()), bar, Language::English, palette, art);
            })
        };
        let ids = |art: &Option<Artwork>| {
            let (sky, models) = art.as_ref().unwrap().textures.as_ref().unwrap();
            (sky.id(), models.id())
        };
        draw(&window, 0.0, &mut art);
        let before = ids(&art);
        window.resize(vec2(640.0, 400.0), 1.0, 1.0);
        draw(&window, 1.0, &mut art);
        draw(&window, 2.0, &mut art);
        let out = draw(&window, 3.0, &mut art);
        assert_eq!(out.repaint_delay, Duration::MAX);
        assert_eq!(ids(&art), before);
    }

    #[test]
    fn embedded_textures_decode_and_atlas_cells_are_square() {
        for sky in [DAWN, DUSK] {
            assert_eq!(decode(sky).unwrap().size, [1536, 928]);
        }
        assert_eq!(decode(MODELS).unwrap().size, [640, 640]);
    }
}
