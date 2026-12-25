use app_design::theme::Palette;
use egui::{Color32, ColorImage, TextureHandle, TextureOptions, Ui};
use vello_cpu::kurbo::{Affine, BezPath, RoundedRect, Shape};
use vello_cpu::{
    Pixmap, RenderContext, Resources,
    peniko::{Color, Fill, Gradient},
};
use xml::reader::{EventReader, XmlEvent};

use super::AGENTS;

#[derive(Default)]
pub(super) struct Logos {
    textures: [Option<TextureHandle>; AGENTS.len()],
    size: u16,
    ink: Color32,
}

impl Logos {
    pub fn get(&mut self, ui: &Ui, index: usize) -> Option<&TextureHandle> {
        let ink = Palette::of(ui.ctx()).foreground;
        let size = (112. * ui.pixels_per_point()).round().clamp(32., 384.) as u16;
        if self.size != size || self.ink != ink {
            self.size = size;
            self.ink = ink;
            self.textures = Default::default();
        }
        let texture = &mut self.textures[index];
        if texture.is_none() {
            let (_, name, source) = AGENTS[index];
            let image = render(source, size, ink)?;
            *texture = Some(ui.ctx().load_texture(name, image, TextureOptions::LINEAR));
        }
        texture.as_ref()
    }
}

fn color(value: &str) -> Option<Color> {
    let hex = value.strip_prefix('#')?;
    if hex == "fff" {
        return Some(Color::WHITE);
    }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    Some(Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

// The bundled flat logos use square view boxes, filled paths and rounded tiles.
// Monochrome logos follow the foreground. Tiles retain the SVG default of black for details.
pub(super) fn render(source: &str, size: u16, ink: Color32) -> Option<ColorImage> {
    let ink = if source.contains("<rect") { Color32::BLACK } else { ink };
    let mut ctx = RenderContext::new(size, size);
    let mut stops = Vec::new();
    let mut gradient = None;
    for event in EventReader::from_str(source) {
        let XmlEvent::StartElement { name, attributes, .. } = event.ok()? else {
            continue;
        };
        let attr = |key: &str| {
            attributes
                .iter()
                .find(|a| a.name.local_name == key)
                .map(|a| a.value.as_str())
        };
        let number = |key| attr(key)?.parse::<f64>().ok();
        let path = match name.local_name.as_str() {
            "svg" => {
                let mut parts = attr("viewBox")?.split_whitespace().map(str::parse::<f64>);
                let (x, y, w) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
                ctx.set_transform(Affine::scale(f64::from(size) / w) * Affine::translate((-x, -y)));
                continue;
            }
            "linearGradient" => {
                gradient = Some(Gradient::new_linear(
                    (number("x1")?, number("y1")?),
                    (number("x2")?, number("y2")?),
                ));
                continue;
            }
            "stop" => {
                stops.push((number("offset").unwrap_or(0.) as f32, color(attr("stop-color")?)?));
                continue;
            }
            "path" => BezPath::from_svg(attr("d")?).ok()?,
            "rect" => RoundedRect::new(0., 0., number("width")?, number("height")?, number("rx")?).to_path(0.01),
            _ => continue,
        };
        match attr("fill") {
            Some(value) if value.starts_with("url(") => ctx.set_paint(gradient.clone()?.with_stops(stops.as_slice())),
            Some(value) => ctx.set_paint(color(value)?),
            None => ctx.set_paint(Color::from_rgba8(
                ink.r(),
                ink.g(),
                ink.b(),
                (255. * number("fill-opacity").unwrap_or(1.)) as u8,
            )),
        }
        ctx.set_fill_rule(if attr("fill-rule") == Some("evenodd") {
            Fill::EvenOdd
        } else {
            Fill::NonZero
        });
        ctx.fill_path(&path);
    }
    let mut pixels = Pixmap::new(size, size);
    ctx.flush();
    ctx.render(&mut pixels, &mut Resources::new());
    Some(ColorImage::from_rgba_premultiplied(
        [size.into(); 2],
        pixels.data_as_u8_slice(),
    ))
}
