use super::catalog::SVG;
use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions, Theme};
use resvg::{tiny_skia, usvg};
use std::{collections::HashMap, sync::mpsc, thread};

const LIMIT: usize = 128;

#[derive(Default)]
pub(super) struct Cache {
    variant: Option<(Theme, u32)>,
    textures: HashMap<usize, Texture>,
    tick: u64,
    worker: Option<Worker>,
}

struct Texture {
    handle: Option<TextureHandle>,
    last_used: u64,
}

impl Cache {
    pub(super) fn begin(&mut self, ctx: &Context, pixels: u32) {
        let variant = (ctx.theme(), pixels);
        if self.variant != Some(variant) {
            // Dropping the receiver also discards late results for the old scale.
            *self = Self {
                variant: Some(variant),
                ..Self::default()
            };
        }
        if let Some(worker) = &self.worker {
            for (id, image) in worker.results.try_iter() {
                if let Some(slot) = self.textures.get_mut(&id) {
                    slot.handle = upload(ctx, image);
                }
            }
        }
    }

    pub(super) fn texture(&mut self, ctx: &Context, id: usize) -> Option<TextureId> {
        self.tick += 1;
        if let Some(slot) = self.textures.get_mut(&id) {
            slot.last_used = self.tick;
            return slot.handle.as_ref().map(TextureHandle::id);
        }
        if self.textures.len() == LIMIT {
            let oldest = *self.textures.iter().min_by_key(|(_, t)| t.last_used)?.0;
            self.textures.remove(&oldest);
        }
        let (theme, pixels) = self.variant?;
        let svg = SVG.get(id)?;
        // Layered PNGs and large paths can take longer than a frame to decode.
        let handle = if svg.len() > 16 * 1024 {
            if self.worker.is_none() {
                self.worker = Worker::start(ctx.clone(), pixels, theme);
            }
            if let Some(worker) = &self.worker {
                let _ = worker.requests.send(id);
            }
            None
        } else {
            upload(ctx, render(svg, pixels, theme))
        };
        let texture = handle.as_ref().map(TextureHandle::id);
        self.textures.insert(
            id,
            Texture {
                handle,
                last_used: self.tick,
            },
        );
        texture
    }
}

struct Worker {
    requests: mpsc::Sender<usize>,
    results: mpsc::Receiver<(usize, Option<ColorImage>)>,
}

impl Worker {
    fn start(ctx: Context, pixels: u32, theme: Theme) -> Option<Self> {
        let (requests, queue) = mpsc::channel::<usize>();
        let (ready, results) = mpsc::channel();
        thread::Builder::new()
            .name("filesystem-icons".into())
            .spawn(move || {
                for id in queue {
                    if ready.send((id, render(SVG[id], pixels, theme))).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self { requests, results })
    }
}

fn upload(ctx: &Context, image: Option<ColorImage>) -> Option<TextureHandle> {
    Some(ctx.load_texture("filesystem_icon", image?, TextureOptions::LINEAR))
}

pub(super) fn render(svg: &str, pixels: u32, theme: Theme) -> Option<ColorImage> {
    let mut image = rasterize(svg, pixels)?;
    super::contrast::adjust(image.pixels_mut(), theme);
    Some(image)
}

pub(super) fn rasterize(svg: &str, pixels: u32) -> Option<ColorImage> {
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_str(svg, &options).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(pixels, pixels)?;
    let size = tree.size();
    let edge = pixels as f32;
    let scale = edge / size.width().max(size.height());
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (edge - size.width() * scale) * 0.5,
        (edge - size.height() * scale) * 0.5,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    if pixmap.pixels().iter().all(|p| p.alpha() == 0) {
        return None;
    }
    Some(ColorImage::from_rgba_premultiplied([pixels as usize; 2], pixmap.data()))
}

#[cfg(test)]
#[test]
fn evicts_the_least_recently_used_texture() {
    let ctx = Context::default();
    let mut cache = Cache::default();
    cache.begin(&ctx, 16);
    let mut ids = SVG
        .iter()
        .enumerate()
        .filter_map(|(i, svg)| (svg.len() < 2048).then_some(i));
    let first = ids.next().unwrap();
    let hot = cache.texture(&ctx, first).unwrap();
    let cold = cache.texture(&ctx, ids.next().unwrap()).unwrap();
    for id in ids.by_ref().take(LIMIT - 2) {
        cache.texture(&ctx, id).unwrap();
    }
    assert_eq!(cache.texture(&ctx, first), Some(hot));
    cache.texture(&ctx, ids.next().unwrap()).unwrap();
    assert_eq!(cache.textures.len(), LIMIT);
    assert!(ctx.tex_manager().read().meta(cold).is_none());
    assert_eq!(cache.texture(&ctx, first), Some(hot));
}
