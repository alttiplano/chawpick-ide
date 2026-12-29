use super::{ProjectAction, button_font, control, single_line};
use app_design::components::paint_close_icon;
use app_design::theme::{self, Accent, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Rect, Ui, pos2, vec2};
use std::path::{Path, PathBuf};

pub(super) fn show(ui: &mut Ui, language: Language, recent: &[PathBuf]) -> Option<ProjectAction> {
    let palette = Palette::of(ui.ctx());
    let heading = egui::RichText::new(language.text(Text::RecentProjects))
        .font(button_font(ui))
        .color(palette.foreground);
    ui.add(egui::Label::new(heading).selectable(false));
    ui.add_space(8.);
    if recent.is_empty() {
        let empty = egui::RichText::new(language.text(Text::NoRecentProjects)).color(palette.muted);
        ui.add(egui::Label::new(empty).selectable(false));
        return None;
    }

    let stacked = ui.available_width() < 320.;
    let line = button_font(ui).size + 5.;
    let height = if stacked { line * 2. + 12. } else { line + 20. };
    egui::ScrollArea::vertical()
        .id_salt("recent_projects")
        .max_height(4. * height)
        .min_scrolled_height(height)
        .show(ui, |ui| {
            let mut action = None;
            ui.spacing_mut().item_spacing.y = 0.;
            for path in recent {
                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
                let row_rect = rect.with_max_x(rect.right() - 36.);
                let response = control(
                    ui,
                    row_rect.shrink(3.),
                    ui.scope_id().with(path),
                    &path.to_string_lossy(),
                );
                if response.gained_focus() {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    action = Some(ProjectAction::Open(vec![path.clone()]));
                }
                let remove = remove_button(ui, language, rect, path);
                if remove.clicked() {
                    action = Some(ProjectAction::RemoveRecent(path.clone()));
                }
                if ui.is_rect_visible(rect) {
                    row(ui, &response, row_rect, path, stacked);
                    response.on_hover_text(path.to_string_lossy());
                }
            }
            action
        })
        .inner
}

fn remove_button(ui: &Ui, language: Language, row: Rect, path: &Path) -> egui::Response {
    let label = language.text(Text::RemoveRecentProject);
    let center = row.right_center() - vec2(18., 0.);
    let rect = Rect::from_center_size(center, egui::Vec2::splat(26.));
    let response = control(ui, rect, ui.scope_id().with(("remove_recent", path)), label);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(rect) {
        let palette = Palette::of(ui.ctx());
        let hovered = response.hovered() || response.has_focus();
        if hovered {
            let fill = if response.is_pointer_button_down_on() {
                palette.control_pressed
            } else {
                palette.control_hover
            };
            ui.painter().rect_filled(rect, theme::BUTTON_RADIUS, fill);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                theme::BUTTON_RADIUS,
                (theme::FOCUS_RING, Accent::of(ui.ctx())),
                egui::StrokeKind::Inside,
            );
        }
        paint_close_icon(
            ui.painter(),
            center,
            if hovered { palette.foreground } else { palette.muted },
        );
    }
    response.on_hover_text(label)
}

fn row(ui: &Ui, response: &egui::Response, rect: Rect, path: &Path, stacked: bool) {
    let accent = Accent::of(ui.ctx());
    if response.hovered() || response.has_focus() {
        let alpha = if response.is_pointer_button_down_on() {
            0.24
        } else {
            0.14
        };
        ui.painter()
            .rect_filled(response.rect, theme::BUTTON_RADIUS, accent.gamma_multiply(alpha));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            theme::BUTTON_RADIUS,
            (theme::FOCUS_RING, accent),
            egui::StrokeKind::Inside,
        );
    }
    let palette = Palette::of(ui.ctx());
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    let parent = path.parent().unwrap_or(Path::new("")).to_string_lossy();
    let left = rect.left() + 50.;
    let right = rect.right() - 14.;
    let width = (right - left).max(1.);
    let center = rect.center().y;
    folder(ui, pos2(rect.left() + 25., center), accent);
    let name_font = button_font(ui);
    let offset = if stacked { (name_font.size + 5.) / 2. } else { 0. };
    let name = single_line(
        ui,
        &name,
        name_font,
        palette.foreground,
        if stacked { width } else { width * 0.55 },
    );
    let remaining = if stacked { width } else { width - name.size().x - 12. };
    let parent = single_line(
        ui,
        &parent,
        egui::TextStyle::Body.resolve(ui.style()),
        palette.muted,
        remaining,
    );
    let x = if stacked { left } else { right - parent.size().x };
    ui.painter().galley(
        pos2(left, center - offset - name.size().y / 2.),
        name,
        palette.foreground,
    );
    ui.painter()
        .galley(pos2(x, center + offset - parent.size().y / 2.), parent, palette.muted);
}

fn folder(ui: &Ui, center: egui::Pos2, accent: egui::Color32) {
    let painter = ui.painter();
    let at = |x, y| center + vec2(x, y);
    let back = accent.lerp_to_gamma(egui::Color32::BLACK, 0.24);
    painter.rect_filled(Rect::from_min_max(at(-12., -9.), at(-2., -3.)), 1.5, back);
    painter.rect_filled(Rect::from_min_max(at(-12., -6.), at(9., 9.)), 1.5, back);
    let flap = vec![
        at(-11.5, 8.),
        at(-8., -3.),
        at(-7., -4.),
        at(12., -4.),
        at(13., -3.),
        at(9.5, 8.),
        at(8., 9.),
        at(-11., 9.),
    ];
    let front = accent.lerp_to_gamma(egui::Color32::WHITE, 0.12);
    painter.add(egui::Shape::convex_polygon(flap, front, egui::Stroke::NONE));
}
