use crate::ide::file_icons::{Icons, Kind, SIZE};
use app_design::theme::{Accent, Palette};
use app_editor::syntax::Symbol;
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Ui, vec2};
use std::path::{Path, PathBuf};

const HEIGHT: f32 = 24.;
const GAP: f32 = 10.;

pub(super) fn show(
    ui: &mut Ui,
    language: Language,
    root: &Path,
    path: &Path,
    icons: &mut Icons,
    symbols: &[Symbol],
) -> (Option<PathBuf>, Option<usize>) {
    let relative = path
        .strip_prefix(root)
        .unwrap_or_else(|_| Path::new(path.file_name().unwrap_or_default()));
    let external = !path.starts_with(root);
    let palette = Palette::of(ui.ctx());
    let font = egui::TextStyle::Small.resolve(ui.style());
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), HEIGHT));
    let painter = ui.painter_at(row);
    let syntax = app_design::theme::syntax::Syntax::of(ui.ctx());
    painter.rect_filled(row, 0., syntax.trail);
    painter.hline(row.x_range(), row.bottom() - 0.5, (1., palette.control_pressed));
    let mut free = (row.width() - 6.).max(1.);
    let name = relative.file_name().unwrap_or_default();
    let icon = if symbols.is_empty() && free > SIZE + 40. {
        SIZE + 4.
    } else {
        0.
    };
    let mut job =
        egui::text::LayoutJob::simple_singleline(name.to_string_lossy().into_owned(), font.clone(), syntax.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((free - icon - 6.).max(1.));
    let text = painter.layout_job(job);
    let width = text.size().x + icon + 6.;
    free -= width;
    let mut labels = Vec::new();
    for symbol in symbols.iter().rev() {
        let galley = painter.layout_no_wrap(symbol.name.clone(), font.clone(), syntax.trail_text);
        let width = galley.size().x + 6.;
        if free < GAP + width {
            break;
        }
        free -= GAP + width;
        labels.push((symbol, galley, width));
    }
    let mut x = row.left() + 3. + free.max(0.) * 0.5;
    let separator = |x: f32| {
        let c = egui::pos2(x + GAP * 0.5, row.center().y);
        painter.add(egui::Shape::line(
            vec![c - vec2(2., 3.), c + vec2(1., 0.), c + vec2(-2., 3.)],
            (1., palette.muted),
        ));
    };
    let mut reveal = None;
    let rect = Rect::from_min_size(egui::pos2(x, row.top()), vec2(width, HEIGHT));
    let focused = if external {
        false
    } else {
        let response = ui
            .interact(rect, ui.scope_id().with(("breadcrumb", relative)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                language.text_with(Text::RevealInExplorer, &[("path", &relative.to_string_lossy())]),
            )
        });
        if response.clicked() {
            if response.clicked_by(egui::PointerButton::Primary) {
                response.surrender_focus();
            }
            reveal = Some(path.to_owned());
        }
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect.shrink(1.), 3., palette.control_hover);
        }
        response.on_hover_text(relative.to_string_lossy().as_ref()).has_focus()
    };
    if icon > 0. {
        let target = Rect::from_center_size(rect.left_center() + vec2(3. + SIZE / 2., 0.), egui::Vec2::splat(SIZE));
        icons.paint(ui, Kind::File, name, Some(relative), target);
    }
    painter.galley_with_override_text_color(
        rect.left_center() + vec2(3. + icon, -text.size().y / 2.),
        text,
        if focused { Accent::of(ui.ctx()) } else { syntax.text },
    );
    x += width;
    let mut jump = None;
    for (symbol, text, width) in labels.into_iter().rev() {
        separator(x);
        x += GAP;
        let rect = Rect::from_min_size(egui::pos2(x, row.top()), vec2(width, HEIGHT));
        let response = ui
            .interact(
                rect,
                ui.scope_id().with(("symbol", symbol.identity())),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                language.text_with(Text::JumpToSymbol, &[("name", &symbol.name)]),
            )
        });
        if response.clicked() {
            if response.clicked_by(egui::PointerButton::Primary) {
                response.surrender_focus();
            }
            jump = Some(symbol.declaration.start);
        }
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect.shrink(1.), 3., palette.control_hover);
        }
        let color = if response.has_focus() {
            Accent::of(ui.ctx())
        } else if response.hovered() {
            syntax.tab_hover_text
        } else {
            syntax.trail_text
        };
        painter.galley_with_override_text_color(rect.left_center() + vec2(3., -text.size().y / 2.), text, color);
        x += width;
    }
    (reveal, jump)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};
    use app_window::test_support::pointer;

    #[test]
    fn menu_centers_the_file_icon_and_name_together() {
        let window = Window::new(vec2(160., 100.), 1., 1.);
        let mut icons = Icons::default();
        let widgets = window.frame(vec![], |ui| {
            icons.begin(ui);
            show(
                ui,
                Language::English,
                Path::new("project"),
                Path::new("project/example.md"),
                &mut icons,
                &[],
            );
        });
        let label = Language::English.text_with(Text::RevealInExplorer, &[("path", "example.md")]);
        assert!((find(&widgets, &label).rect.center().x - window.screen().center().x).abs() < 1.);
    }

    #[test]
    fn nested_files_show_only_the_filename_and_reveal_the_native_path() {
        let root = Path::new("project");
        let parent = PathBuf::from("long-folder-name").join("src").join("项目");
        let file = parent.join("main.rs");
        for language in Language::ALL {
            let mut window = Window::new(vec2(580., 100.), 1., 1.);
            let mut icons = Icons::default();
            let mut draw = |window: &Window, events| {
                let mut target = None;
                let output = window.run(events, |ui| {
                    icons.begin(ui);
                    target = target
                        .take()
                        .or(show(ui, language, root, &root.join(&file), &mut icons, &[]).0);
                });
                (output, target)
            };
            for width in [580., 160., 98.] {
                window.resize(vec2(width, 100.), 1., 1.);
                let out = draw(&window, vec![]).0;
                assert!(out.shapes.iter().any(
                    |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="main.rs" && !t.galley.elided)
                ));
                let key = language.text_with(Text::RevealInExplorer, &[("path", &file.to_string_lossy())]);
                let rect = find(&out.widgets, &key).rect;
                assert!(window.screen().contains_rect(rect));
                assert!((rect.center().x - window.screen().center().x).abs() < 1.);
                assert!(
                    !out.shapes
                        .iter()
                        .any(|item| matches!(&item.shape, egui::Shape::Text(t) if t.galley.text()=="项目"))
                );
                draw(&window, pointer(rect.center(), Some(true)));
                assert_eq!(
                    draw(&window, pointer(rect.center(), Some(false))).1,
                    Some(root.join(&file))
                );
            }
        }
    }
}
