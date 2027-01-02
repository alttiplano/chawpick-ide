mod drop_zone;
mod picker;
mod recent_projects;

use super::ProjectAction;
use app_design::theme::{self, Accent, Palette, fonts};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, Sense, Shape, Ui, pos2, vec2};
use std::path::PathBuf;

const WORDMARK: &str = app_assets::logo!("chawpick/wordmark.svg");

#[derive(Default)]
pub(in crate::ide) struct Welcome {
    wordmark: Option<egui::TextureHandle>,
    picker: picker::Picker,
    restore_focus: bool,
    drops: app_window::FileDrops,
    file_drop: bool,
    drop_blocked: bool,
    animate_drop: bool,
}

fn pick_folder(language: Language) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(language.text(Text::OpenFolder))
        .pick_folder()
}

impl Welcome {
    pub(in crate::ide) fn prepare_drop(
        &mut self,
        frame: &eframe::Frame,
        ctx: &egui::Context,
        blocked: bool,
        motion: app_design::motion::MotionPreference,
    ) {
        self.animate_drop = motion == app_design::motion::MotionPreference::Normal;
        self.drop_blocked = blocked || matches!(self.picker, picker::Picker::Waiting(_));
        self.file_drop = self.drops.update(frame, ctx, !self.drop_blocked);
    }

    pub(in crate::ide) fn poll(&mut self) -> Option<ProjectAction> {
        let path = self.picker.poll()?;
        self.restore_focus = false;
        Some(ProjectAction::Open(vec![path]))
    }

    pub(in crate::ide) fn pick(&mut self, ctx: &egui::Context, language: Language) {
        self.picker.start(ctx, move || pick_folder(language));
    }

    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, recent: &[PathBuf]) -> Option<ProjectAction> {
        self.show_with(ui, language, recent, move || pick_folder(language))
    }

    fn show_with(
        &mut self,
        ui: &mut Ui,
        language: Language,
        recent: &[PathBuf],
        pick: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) -> Option<ProjectAction> {
        let enabled = self.file_drop
            && !self.drop_blocked
            && ui.is_enabled()
            && !matches!(self.picker, picker::Picker::Waiting(_));
        let (dragging, dropped) = if enabled {
            let (hover, action) = drop_zone::input(ui, self.drops.take());
            ((hover || self.drops.hovering()) && action.is_none(), action)
        } else {
            (false, None)
        };
        let duration = if dragging && self.animate_drop { 0.12 } else { 0.0 };
        let progress = ui
            .ctx()
            .animate_bool_with_time(ui.scope_id().with("folder_hover"), dragging, duration);
        let banner_bottom = dragging.then(|| drop_zone::show(ui, language, progress));
        egui::ScrollArea::vertical()
            .id_salt("welcome")
            .min_scrolled_height(1.)
            .show(ui, |ui| {
                if matches!(self.picker, picker::Picker::Waiting(_)) {
                    ui.disable();
                }
                let area = ui.available_rect_before_wrap();
                let width = content_width(area);
                let button = self.header(ui, language, banner_bottom);
                if ui.is_enabled() && std::mem::take(&mut self.restore_focus) {
                    button.request_focus();
                }
                if button.clicked() && dropped.is_none() && !dragging {
                    self.restore_focus = !button.clicked_by(egui::PointerButton::Primary);
                    self.drops = app_window::FileDrops::default();
                    self.picker.start(ui.ctx(), pick);
                }
                if dragging {
                    return None;
                }
                let mut list = ui.available_rect_before_wrap();
                list.set_width(width);
                list.set_center(pos2(area.center().x, list.center().y));
                ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                    if matches!(self.picker, picker::Picker::Failed) {
                        ui.colored_label(Palette::of(ui.ctx()).danger, language.text(Text::FolderOpenFailed));
                    }
                    dropped.or(recent_projects::show(ui, language, recent))
                })
                .inner
            })
            .inner
    }

    fn header(&mut self, ui: &mut Ui, language: Language, banner_bottom: Option<f32>) -> Response {
        let palette = Palette::of(ui.ctx());
        let area = ui.available_rect_before_wrap();
        let width = content_width(area);
        let left = area.center().x - width / 2.;
        let label = language.text(Text::OpenFolder);
        let font = button_font(ui);
        let text_width = ui
            .painter()
            .layout_no_wrap(label.into(), font.clone(), palette.foreground)
            .size()
            .x;
        let button_width = (text_width + 74.).max(180.).min(width);
        let button_height = (font.size + 20.).max(38.);
        let stacked = width < button_width + 196.;
        let brand_width = if stacked {
            width.min(182.)
        } else {
            (width * 0.4).min(302.).min(width - button_width - 16.)
        };
        let brand_size = vec2(brand_width, brand_width * 22. / 91.);
        let height = if stacked {
            brand_size.y + 12. + button_height
        } else {
            brand_size.y.max(button_height)
        };
        let mut top = area.top() + (area.height() * 0.15).min((area.height() - height - 100.).max(0.) * 0.5);
        if let Some(bottom) = banner_bottom {
            top = top.max(bottom + 5.);
        }
        let brand = if stacked {
            Align2::CENTER_TOP.anchor_size(pos2(area.center().x, top), brand_size)
        } else {
            Align2::LEFT_CENTER.anchor_size(pos2(left, top + height / 2.), brand_size)
        };
        crate::ide::svg::paint_icon(ui, &mut self.wordmark, WORDMARK, 91., brand, palette.foreground);
        ui.interact(brand, ui.scope_id().with("brand"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, app_brand::DISPLAY_NAME));
        let size = vec2(button_width, button_height);
        let button = if stacked {
            Align2::CENTER_BOTTOM.anchor_size(pos2(area.center().x, top + height), size)
        } else {
            Align2::RIGHT_CENTER.anchor_size(pos2(left + width, top + height / 2.), size)
        };
        let response = control(ui, button, ui.scope_id().with("open_folder"), label);
        let ink = button_face(ui, &response);
        let icon = if button_width >= text_width + 60. { 30. } else { 0. };
        let text = single_line(ui, label, font, ink, button_width - icon - 30.);
        let center = button.center() + vec2(icon * 0.5, 0.);
        let origin = center - text.size() * 0.5;
        if icon > 0. {
            folder_outline(ui, pos2(origin.x - 20., center.y), ink);
        }
        let response = if text.elided {
            response.on_hover_text(label)
        } else {
            response
        };
        ui.painter().galley(origin, text, ink);
        let mut divider = top + height + 20.;
        if self.file_drop {
            let label = language.text(Text::DropFolderHint);
            let font = egui::TextStyle::Body.resolve(ui.style());
            let mut job = egui::text::LayoutJob::simple(label.into(), font, palette.muted, button.width());
            job.halign = egui::Align::Center;
            let hint = ui.painter().layout_job(job);
            let origin = button.center_bottom() + vec2(0., 7.);
            divider = divider.max(origin.y + hint.size().y + 18.);
            if banner_bottom.is_none() {
                ui.interact(
                    Rect::from_center_size(origin + vec2(0., hint.size().y / 2.), hint.size()),
                    ui.scope_id().with("drop_hint"),
                    Sense::hover(),
                )
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
                ui.painter().galley(origin, hint, palette.muted);
            }
        }
        ui.painter()
            .hline(left..=left + width, divider, (1., palette.muted.gamma_multiply(0.5)));
        ui.add_space(divider - area.top() + 18.);
        response
    }
}

fn content_width(area: Rect) -> f32 {
    (area.width() * 0.86).clamp(1., 820.)
}

fn button_font(ui: &Ui) -> FontId {
    let mut font = egui::TextStyle::Button.resolve(ui.style());
    font.family = fonts::bold_family(ui, font.family);
    font.size += 2.;
    font
}

fn single_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    ui.painter().layout_job(job)
}

fn control(ui: &Ui, rect: Rect, id: egui::Id, label: &str) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
    }
    response
}

fn button_face(ui: &Ui, response: &Response) -> Color32 {
    let accent = Accent::current(ui.ctx());
    let base = accent.color(ui.ctx().theme());
    let ink = accent.on_color(ui.ctx().theme());
    let fill = if response.is_pointer_button_down_on() {
        base.lerp_to_gamma(ink, 0.04)
    } else if response.hovered() {
        base.lerp_to_gamma(Palette::of(ui.ctx()).foreground, 0.12)
    } else {
        base
    };
    let bevel = |rect: Rect| {
        let slant = (rect.width() * 0.1).min(14.);
        let a = rect.left_top() + vec2(slant, 0.);
        let b = rect.right_top();
        let c = rect.right_bottom() - vec2(slant, 0.);
        let d = rect.left_bottom();
        let edge = vec2(2., 0.);
        let slope = vec2(-2. * slant / rect.height(), 2.);
        vec![
            a + edge,
            b - edge,
            b + slope,
            c - slope,
            c - edge,
            d + edge,
            d - slope,
            a + slope,
        ]
    };
    ui.painter()
        .add(Shape::convex_polygon(bevel(response.rect), fill, egui::Stroke::NONE));
    if response.has_focus() {
        ui.painter().add(Shape::closed_line(
            bevel(response.rect.expand(theme::FOCUS_RING_OFFSET)),
            (theme::FOCUS_RING, base),
        ));
    }
    ink
}

fn folder_outline(ui: &Ui, center: egui::Pos2, color: Color32) {
    let path = [(-9., -7.), (-3., -7.), (0., -4.), (9., -4.), (9., 7.), (-9., 7.)];
    ui.painter().add(egui::Shape::closed_line(
        path.into_iter().map(|(x, y)| center + vec2(x, y)).collect(),
        (2., color),
    ));
}

#[cfg(test)]
mod tests;
