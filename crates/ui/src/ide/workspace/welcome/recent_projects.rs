use super::{ProjectAction, button_font, control, folder, single_line};
use app_design::theme::{Accent, Palette};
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
                let response = control(ui, rect.shrink(3.), ui.scope_id().with(path), &path.to_string_lossy());
                if response.gained_focus() {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    action = Some(ProjectAction::Open(vec![path.clone()]));
                }
                if ui.is_rect_visible(rect) {
                    row(ui, rect, path, stacked);
                    response.on_hover_text(path.to_string_lossy());
                }
            }
            action
        })
        .inner
}

fn row(ui: &Ui, rect: Rect, path: &Path, stacked: bool) {
    let palette = Palette::of(ui.ctx());
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    let parent = path.parent().unwrap_or(Path::new("")).to_string_lossy();
    let left = rect.left() + 42.;
    let right = rect.right() - 14.;
    let width = (right - left).max(1.);
    let center = rect.center().y;
    folder(ui, pos2(rect.left() + 23., center), Accent::of(ui.ctx()));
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
