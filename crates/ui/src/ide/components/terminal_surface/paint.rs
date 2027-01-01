use super::{Grid, Screen, Selection, Ui};
use app_design::theme::{Accent, Palette, fonts, syntax::Syntax};
use app_terminal::{Cell, Color};
use eframe::egui::{Color32, Rect, Stroke, StrokeKind, TextFormat, Theme, text::LayoutJob, vec2};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Rows(Vec<Option<Row>>);

struct Row {
    source: Arc<[Cell]>,
    runs: Vec<Run>,
}

struct Run {
    start: usize,
    width: usize,
    text: String,
}

impl Row {
    fn new(source: &Arc<[Cell]>) -> Self {
        let mut runs = Vec::new();
        let mut x = 0;
        while x < source.len() {
            let cell = &source[x];
            let start = x;
            x += 1;
            if cell.width == 0 {
                continue;
            }
            let mut text = cell.text.clone();
            // Keep complex graphemes on explicit cell boundaries even with fallback fonts.
            if cell.width == 1 && text.len() == 1 {
                while x < source.len() && joins(cell, &source[x]) {
                    text.push_str(&source[x].text);
                    x += 1;
                }
            } else if text.is_empty() && cell.width == 1 {
                while x < source.len() && source[x].text.is_empty() && same_style(cell, &source[x]) {
                    x += 1;
                }
            }
            if !text.is_empty()
                || cell.background != Color::Default
                || cell.inverse
                || cell.underline
                || cell.strikethrough
            {
                runs.push(Run {
                    start,
                    width: (x - start).max(cell.width as usize),
                    text,
                });
            }
        }
        Self {
            source: source.clone(),
            runs,
        }
    }
}

fn joins(a: &Cell, b: &Cell) -> bool {
    b.text.len() == 1 && same_style(a, b)
}

fn same_style(a: &Cell, b: &Cell) -> bool {
    b.width == 1
        && a.foreground == b.foreground
        && a.background == b.background
        && a.bold == b.bold
        && a.italic == b.italic
        && a.underline == b.underline
        && a.strikethrough == b.strikethrough
        && a.inverse == b.inverse
        && a.hidden == b.hidden
        && a.faint == b.faint
}

impl Rows {
    pub(super) fn paint(&mut self, ui: &Ui, grid: &Grid, screen: &Screen, selection: &Selection, focus: bool) {
        let palette = Palette::of(ui.ctx());
        let syntax = Syntax::of(ui.ctx());
        let theme = ui.ctx().theme();
        let painter = ui.painter_at(grid.rect);
        let clip = painter.clip_rect();
        painter.rect_filled(grid.rect, 0., palette.background);
        let bold = eframe::egui::FontId::new(grid.font.size, fonts::bold_family(ui, grid.font.family.clone()));
        let spacing = ui.fonts_mut(|f| {
            [
                grid.cell.x - f.glyph_width(&grid.font, '0'),
                grid.cell.x - f.glyph_width(&bold, '0'),
            ]
        });
        self.0.resize_with(screen.rows.len(), || None);
        let mut cursor_text = None;
        let first = ((clip.top() - grid.rect.top()) / grid.cell.y) as usize;
        let last = ((clip.bottom() - grid.rect.top()) / grid.cell.y).ceil() as usize;
        for y in first..last.min(screen.rows.len()) {
            let source = &screen.rows[y];
            let cache = &mut self.0[y];
            if cache.as_ref().is_some_and(|row| !Arc::ptr_eq(&row.source, source)) {
                *cache = None;
            }
            let row = cache.get_or_insert_with(|| Row::new(source));
            for run in &row.runs {
                let rect = Rect::from_min_size(grid.position(run.start, y), grid.cell * vec2(run.width as f32, 1.));
                if !clip.intersects(rect) {
                    continue;
                }
                let cell = &source[run.start];
                let mut fg = color(cell.foreground, palette.foreground, theme);
                let mut bg = color(cell.background, palette.background, theme);
                if cell.inverse {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if bg != palette.background {
                    painter.rect_filled(rect, 0., bg);
                }
                if cell.hidden {
                    continue;
                }
                if cell.faint {
                    fg = fg.lerp_to_gamma(bg, 0.4);
                }
                if !run.text.is_empty() {
                    let font = if cell.bold { &bold } else { &grid.font };
                    let mut job = LayoutJob::default();
                    job.append(
                        &run.text,
                        0.,
                        TextFormat {
                            font_id: font.clone(),
                            color: fg,
                            extra_letter_spacing: spacing[usize::from(cell.bold)],
                            italics: cell.italic,
                            ..Default::default()
                        },
                    );
                    let galley = painter.layout_job(job);
                    let pos = rect.left_center() - vec2(0., galley.size().y * 0.5);
                    if focus
                        && screen.cursor.is_some_and(|(col, row)| {
                            usize::from(row) == y && (run.start..run.start + run.width).contains(&usize::from(col))
                        })
                    {
                        cursor_text = Some((pos, galley.clone()));
                    }
                    painter.galley(pos, galley, fg);
                }
                for (enabled, height) in [
                    (cell.underline, rect.bottom() - 1.),
                    (cell.strikethrough, rect.center().y),
                ] {
                    if enabled {
                        painter.hline(rect.x_range(), height, Stroke::new(1., fg));
                    }
                }
            }
            if let Some(columns) = selection.columns(y, screen) {
                let rect = Rect::from_min_max(
                    grid.position(*columns.start(), y),
                    grid.position(columns.end() + 1, y + 1),
                );
                painter.rect_filled(
                    rect,
                    0.,
                    if focus {
                        syntax.selection
                    } else {
                        syntax.inactive_selection
                    },
                );
            }
        }
        if let Some((x, y)) = screen.cursor {
            let rect = Rect::from_min_size(grid.position(x.into(), y.into()), grid.cell);
            let blue = Accent::Blue.color(theme);
            if focus {
                painter.rect_filled(rect, 0., blue);
                // Reuse the shaped run so the block never covers the character under it.
                if let Some((pos, text)) = cursor_text {
                    painter.with_clip_rect(rect).galley_with_override_text_color(
                        pos,
                        text,
                        Accent::Blue.on_color(theme),
                    );
                }
            } else {
                painter.rect_stroke(rect, 0., Stroke::new(1., blue), StrokeKind::Inside);
            }
        }
    }
}

fn color(value: Color, default: Color32, theme: Theme) -> Color32 {
    match value {
        Color::Default => default,
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        Color::Indexed(i @ 0..=15) => {
            let code = match theme {
                Theme::Dark => [
                    0x151515, 0xf07178, 0x99ce76, 0xdeb968, 0x78aafa, 0xca8deb, 0x65c4cf, 0xd6d6d6, 0x929292, 0xff8787,
                    0xb2ec94, 0xffd982, 0x9fcaff, 0xe6acff, 0x88e7e7, 0xffffff,
                ],
                Theme::Light => [
                    0x202020, 0xad282e, 0x246a33, 0x825c07, 0x2058a3, 0x833998, 0x08646c, 0xbababa, 0x666666, 0xc52c36,
                    0x157535, 0x956000, 0x1565bd, 0x9347a4, 0x007178, 0xffffff,
                ],
            }[i as usize];
            Color32::from_rgb((code >> 16) as u8, (code >> 8) as u8, code as u8)
        }
        Color::Indexed(i @ 16..=231) => {
            let level = |n: u8| [0, 95, 135, 175, 215, 255][usize::from(n % 6)];
            let n = i - 16;
            Color32::from_rgb(level(n / 36), level(n / 6), level(n))
        }
        Color::Indexed(i) => Color32::from_gray(8 + 10 * (i - 232)),
    }
}
