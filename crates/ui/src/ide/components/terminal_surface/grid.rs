use app_terminal::{Screen, Size};
use eframe::egui::{FontId, Pos2, Rect, Ui, Vec2, vec2};

pub(super) struct Grid {
    pub rect: Rect,
    pub cell: Vec2,
    pub font: FontId,
    pub size: Size,
}

impl Grid {
    pub fn new(ui: &Ui, rect: Rect, size: u8) -> Option<Self> {
        let font = FontId::monospace(size.into());
        let cell = ui.fonts_mut(|f| vec2(f.glyph_width(&font, '0'), f.row_height(&font) + 2.));
        let scale = ui.ctx().pixels_per_point();
        let pixels = (cell * scale).round().max(Vec2::splat(1.));
        let cell = pixels / scale;
        let cell_width = pixels.x as u16;
        let cell_height = pixels.y as u16;
        let columns = ((rect.width() / cell.x).floor() as u16)
            .min(512)
            .min(u16::MAX / cell_width);
        if columns < 2 {
            return None;
        }
        let rows = ((rect.height() / cell.y).floor() as u16)
            .min(256)
            .min(u16::MAX / cell_height)
            .min((65536 / u32::from(columns)) as u16);
        (rows > 0).then_some(Self {
            rect,
            cell,
            font,
            size: Size {
                columns,
                rows,
                cell_width,
                cell_height,
            },
        })
    }

    pub fn position(&self, column: usize, row: usize) -> Pos2 {
        self.rect.min + self.cell * vec2(column as f32, row as f32)
    }

    pub fn point(&self, pos: Pos2, screen: &Screen) -> (usize, usize) {
        let point = (pos - self.rect.min) / self.cell;
        let y = (point.y as usize).min(usize::from(screen.size.rows) - 1);
        let mut x = (point.x as usize).min(usize::from(screen.size.columns) - 1);
        if screen.rows[y][x].width == 0 && x > 0 && screen.rows[y][x - 1].width == 2 {
            x -= 1;
        }
        (y, x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;

    #[test]
    fn physical_grid_fits_fractional_scales_and_ignores_hidden_views() {
        for (window_size, scale, zoom) in [
            (crate::MIN_SIZE, 1.5, 1.25),
            (crate::INITIAL_SIZE, 2., 1.),
            (vec2(16000., 16000.), 1., 1.),
        ] {
            let window = Window::new(window_size, scale, zoom);
            window.frame(vec![], |ui| {
                let rect = window.screen();
                for size in [12, 14, 20] {
                    let grid = Grid::new(ui, rect, size).unwrap();
                    let Size {
                        columns,
                        rows,
                        cell_width,
                        cell_height,
                    } = grid.size;
                    assert!((2..=512).contains(&columns) && (1..=256).contains(&rows));
                    assert!(u32::from(columns) * u32::from(rows) <= 65536);
                    assert!(f32::from(columns * cell_width) <= window_size.x + 0.01);
                    assert!(f32::from(rows * cell_height) <= window_size.y + 0.01);
                    assert!((f32::from(cell_width) - grid.cell.x * scale * zoom).abs() < 0.01);
                }
                assert!(Grid::new(ui, Rect::ZERO, 14).is_none());
                assert!(Grid::new(ui, Rect::from_min_size(Pos2::ZERO, vec2(4., 100.)), 14).is_none());
            });
        }
    }
}
