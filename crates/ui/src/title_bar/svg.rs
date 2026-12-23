//! Monochrome paths and rounded strokes used by the title bar wordmarks.

use eframe::egui::ColorImage;
use vello_cpu::kurbo::{Affine, BezPath, Cap, Circle, Join, Shape, Stroke};
use vello_cpu::{Pixmap, RenderContext, Resources, color::palette::css, peniko::Fill};
use xml::reader::{EventReader, XmlEvent};

fn transform(value: &str) -> Option<Affine> {
    let mut result = Affine::IDENTITY;
    for part in value.split(')').map(str::trim).filter(|s| !s.is_empty()) {
        let (name, args) = part.split_once('(')?;
        let mut numbers = args.split([' ', ',']).filter(|s| !s.is_empty()).map(str::parse::<f64>);
        let x = numbers.next()?.ok()?;
        let y = numbers.next().transpose().ok()?;
        result *= match name.trim() {
            "translate" => Affine::translate((x, y.unwrap_or(0.0))),
            "scale" => Affine::scale_non_uniform(x, y.unwrap_or(x)),
            "skewX" => Affine::skew(x.to_radians().tan(), 0.0),
            _ => return None,
        };
    }
    Some(result)
}

pub(super) fn render(source: &str, scale: f32) -> Option<ColorImage> {
    let mut events = EventReader::from_str(source).into_iter();
    let (width, height) = loop {
        if let XmlEvent::StartElement { attributes, .. } = events.next()?.ok()? {
            let dimension = |key: &str| {
                let attr = attributes.iter().find(|a| a.name.local_name == key)?;
                Some((attr.value.parse::<f32>().ok()? * scale).round() as u16)
            };
            break (dimension("width")?, dimension("height")?);
        }
    };
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return None;
    }
    let mut ctx = RenderContext::new(width, height);
    ctx.set_paint(css::WHITE);
    let mut groups = vec![(Affine::scale(scale.into()), None)];
    for event in events {
        let event = event.ok()?;
        if let XmlEvent::EndElement { name } = &event
            && name.local_name == "g"
        {
            groups.pop()?;
        }
        let XmlEvent::StartElement { name, attributes, .. } = event else {
            continue;
        };
        let attr = |key: &str| {
            attributes
                .iter()
                .find(|a| a.name.local_name == key)
                .map(|a| a.value.as_str())
        };
        let (parent, stroke) = *groups.last()?;
        let matrix = parent * transform(attr("transform").unwrap_or(""))?;
        let path = match name.local_name.as_str() {
            "g" => {
                groups.push((
                    matrix,
                    attr("stroke-width").map(str::parse::<f64>).transpose().ok()?.or(stroke),
                ));
                continue;
            }
            "path" => BezPath::from_svg(attr("d")?).ok()?,
            "circle" => {
                let number = |key| attr(key)?.parse::<f64>().ok();
                Circle::new((number("cx")?, number("cy")?), number("r")?).to_path(0.01)
            }
            _ => continue,
        };
        ctx.set_transform(matrix);
        if let Some(width) = stroke
            && attr("stroke") != Some("none")
        {
            ctx.set_stroke(Stroke::new(width).with_caps(Cap::Round).with_join(Join::Round));
            ctx.stroke_path(&path);
        } else {
            ctx.set_fill_rule(if attr("fill-rule") == Some("evenodd") {
                Fill::EvenOdd
            } else {
                Fill::NonZero
            });
            ctx.fill_path(&path);
        }
    }
    let mut pixels = Pixmap::new(width, height);
    ctx.flush();
    ctx.render(&mut pixels, &mut Resources::new());
    Some(ColorImage::from_rgba_premultiplied(
        [width.into(), height.into()],
        pixels.data_as_u8_slice(),
    ))
}
