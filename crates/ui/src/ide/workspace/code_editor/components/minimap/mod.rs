mod navigation;
use super::super::{Document, DocumentId, Layout, Palette, Rect, Ui, egui};
use app_design::theme::syntax::Syntax;
use app_editor::Snapshot;
use app_tasks::{Executor, Group, Priority};
use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
pub(in crate::ide::workspace::code_editor) use navigation::Track;
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq)]
struct Target {
    id: DocumentId,
    revision: u64,
    size: [usize; 2],
    lines: usize,
    colors: [Color32; 6],
}

impl Target {
    fn new(doc: &Document, rect: Rect, scale: f32, syntax: &Syntax) -> Self {
        let pixels = rect.size() * scale;
        let (width, height) = if doc.lightweight() { (80, 512) } else { (192, 2048) };
        let ink = |name| syntax.ink("", name).color;
        Self {
            id: doc.id(),
            revision: doc.revision(),
            lines: doc.line_count(),
            size: [
                (pixels.x as usize).clamp(1, width),
                (pixels.y as usize).clamp(1, height),
            ],
            colors: [
                syntax.text.gamma_multiply(0.52),
                ink("keyword").gamma_multiply(0.68),
                ink("number").gamma_multiply(0.68),
                ink("string").gamma_multiply(0.68),
                ink("comment").gamma_multiply(0.68),
                ink("punctuation").gamma_multiply(0.52),
            ],
        }
    }

    // Sample a bounded prefix per row. Never depend on viewport-only parser captures.
    fn render(self, snapshot: &Snapshot, cancelled: impl Fn() -> bool) -> Option<ColorImage> {
        let [w, h] = self.size;
        let mut image = ColorImage::filled(self.size, Color32::TRANSPARENT);
        for row in 0..h.min(self.lines) {
            if cancelled() {
                return None;
            }
            let line = (row as u64) * (self.lines as u64) / (h.min(self.lines) as u64);
            let y = row * h / h.min(self.lines);
            let end = ((row + 1) * h / h.min(self.lines)).max(y + 1);
            let mut chars = snapshot.line_chars(line as usize).peekable();
            let mut x = 0;
            let mut quote = None;
            let mut comment = false;
            while x < w {
                let Some(ch) = chars.next() else { break };
                if ch.is_whitespace() {
                    x += if ch == '\t' { 4 } else { 1 };
                    continue;
                }
                let role = if comment || (quote.is_none() && (ch == '#' || ch == '/' && chars.peek() == Some(&'/'))) {
                    comment = true;
                    4
                } else if quote == Some(ch) {
                    quote = None;
                    3
                } else if quote.is_some() {
                    3
                } else if matches!(ch, '"' | '\'' | '`') {
                    quote = Some(ch);
                    3
                } else if ch.is_numeric() {
                    2
                } else if ch.is_ascii_punctuation() {
                    5
                } else if ch.is_uppercase() {
                    1
                } else {
                    0
                };
                for yy in y..end - (usize::from(end - y >= 3)) {
                    image.pixels_mut()[yy * w + x] = self.colors[role];
                }
                x += 1;
            }
        }
        Some(image)
    }
}

struct Pending {
    _group: Group,
    reply: mpsc::Receiver<ColorImage>,
}

#[derive(Default)]
pub(in crate::ide::workspace::code_editor) struct Minimap {
    grab: Option<f32>,
    target: Option<Target>,
    pending: Option<Pending>,
    texture: Option<TextureHandle>,
    previous: Option<ColorImage>,
}

fn band(old: &ColorImage, new: &ColorImage) -> Option<std::ops::Range<usize>> {
    let mut rows = old
        .pixels()
        .chunks_exact(old.width())
        .zip(new.pixels().chunks_exact(new.width()))
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i));
    let first = rows.next()?;
    Some(first..rows.next_back().unwrap_or(first) + 1)
}

impl Minimap {
    pub(in crate::ide::workspace::code_editor) fn paint(
        &mut self,
        ui: &Ui,
        rect: Rect,
        bottom: f32,
        doc: &Document,
        executor: &Executor,
        layout: &Layout,
    ) {
        let ctx = ui.ctx();
        let syntax = layout.syntax;
        let content = rect.with_min_x(rect.left() + 1.);
        let target = Target::new(doc, content, ctx.pixels_per_point(), syntax);
        if self.target != Some(target) {
            self.pending = None;
            if self
                .target
                .is_none_or(|old| old.id != target.id || old.size != target.size || old.colors != target.colors)
            {
                self.texture = None;
                self.previous = None;
            }
            self.target = Some(target);
            let group = executor.group(Priority::Background, 1);
            let snapshot = doc.snapshot();
            let (tx, reply) = mpsc::channel();
            let wake = ctx.clone();
            if group
                .submit(move |token| {
                    if let Some(image) = target.render(&snapshot, || token.cancelled())
                        && !token.cancelled()
                        && tx.send(image).is_ok()
                    {
                        wake.request_repaint();
                    }
                })
                .is_ok()
            {
                self.pending = Some(Pending { _group: group, reply });
            }
        }
        if let Some(work) = &self.pending {
            match work.reply.try_recv() {
                Ok(image) => {
                    self.pending = None;
                    let options = TextureOptions::NEAREST;
                    if let (Some(tex), Some(old)) = (&mut self.texture, &self.previous) {
                        if let Some(rows) = band(old, &image) {
                            let pos = [0, rows.start];
                            tex.set_partial(pos, image.region_by_pixels(pos, [image.width(), rows.len()]), options);
                        }
                    } else {
                        self.texture = Some(ctx.load_texture("code-minimap", image.clone(), options));
                    }
                    self.previous = Some(image);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        // Short files keep a short navigation track over a full-height background.
        let column = rect.with_max_y(bottom);
        let painter = ui.painter_at(column);
        let [right, left] = Palette::surface_gradient(ctx.theme());
        let mut gradient = egui::Mesh::default();
        gradient.colored_vertex(column.left_top(), left);
        gradient.colored_vertex(column.right_top(), right);
        gradient.colored_vertex(column.right_bottom(), right);
        gradient.colored_vertex(column.left_bottom(), left);
        gradient.add_triangle(0, 1, 2);
        gradient.add_triangle(0, 2, 3);
        painter.add(gradient);
        if let Some(tex) = &self.texture {
            painter.image(
                tex.id(),
                content,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        // Blend against the editor canvas so the gradient does not tint the divider.
        let edge = column.with_max_x(content.left());
        painter.rect_filled(edge, 0., syntax.canvas.blend(layout.gutter_line));
    }
}

#[test]
fn minimap_pixels_follow_the_current_palette() {
    let mut docs = app_editor::Session::default();
    docs.open(
        "demo.rs".into(),
        app_editor::Buffer::build(["aA1'x';#"], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(8., 1.));
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        for accent in app_design::theme::Accent::ALL {
            let syntax = Syntax::get(theme, accent);
            let target = Target::new(doc, rect, 1., syntax);
            let pixels = target.render(&doc.snapshot(), || false).unwrap();
            for (i, role) in [
                "",
                "keyword",
                "number",
                "string",
                "string",
                "string",
                "punctuation",
                "comment",
            ]
            .iter()
            .enumerate()
            {
                let opacity = if matches!(*role, "" | "punctuation") {
                    0.52
                } else {
                    0.68
                };
                assert_eq!(pixels.pixels()[i], syntax.ink("", role).color.gamma_multiply(opacity));
            }
        }
    }
}

#[test]
fn bands_follow_edits_and_geometry_but_not_scrolling() {
    let mut docs = app_editor::Session::default();
    docs.open(
        "x.rs".into(),
        app_editor::Buffer::build(["a\nb\nc\nd"], false, || false).unwrap(),
        (),
    );
    let d = docs.active_mut().unwrap();
    let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80., 12.));
    let key = |doc: &Document, scale, theme| {
        Target::new(doc, rect, scale, Syntax::get(theme, app_design::theme::Accent::Blue))
    };
    let initial = key(d, 1., egui::Theme::Dark);
    d.set_visible_lines(2..4);
    assert!(initial == key(d, 1., egui::Theme::Dark));
    assert!(initial != key(d, 1., egui::Theme::Light));
    assert_eq!(key(d, 2., egui::Theme::Dark).size, [160, 24]);
    let draw = |d: &Document| key(d, 1., egui::Theme::Dark).render(&d.snapshot(), || false).unwrap();
    let a = draw(d);
    d.replace(2..3, "7");
    let b = draw(d);
    assert_eq!(band(&a, &b), Some(3..5));
    d.replace(0..0, "x\n");
    assert!(band(&b, &draw(d)).unwrap().end > 5);
    d.delete_line(0);
    assert_eq!(band(&b, &draw(d)), None);
    assert!(initial.render(&d.snapshot(), || true).is_none());
}

#[test]
fn narrow_workspace_releases_resources_and_preserves_choice() {
    use super::super::{Language, Reader};
    use crate::test_support::Window;
    let mut docs = app_editor::Session::default();
    docs.open(
        "x".into(),
        app_editor::Buffer::build([""], false, || false).unwrap(),
        (),
    );
    let mut reader = Reader::default();
    for (width, hidden, shown) in [
        (640., false, true),
        (330., false, false),
        (640., false, true),
        (640., true, false),
    ] {
        let window = Window::new(egui::vec2(width, 400.), 1., 1.);
        reader.minimap_hidden = hidden;
        window.run(vec![], |ui| {
            reader.show(ui, Language::English, docs.active_mut().unwrap(), 14)
        });
        assert_eq!(reader.minimap.target.is_some(), shown);
        assert_eq!(reader.minimap_hidden, hidden);
        if !shown {
            assert!(
                reader.minimap.texture.is_none()
                    && reader.minimap.pending.is_none()
                    && reader.minimap.previous.is_none()
            );
        }
    }
}
