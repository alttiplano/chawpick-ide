mod drop_zone;
mod picker;
mod recent_projects;

use super::ProjectAction;
use app_design::theme::{self, Accent, Palette, fonts};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, Sense, StrokeKind, Ui, pos2, vec2};
use std::path::PathBuf;

const WORDMARK: &str = app_assets::icon!("layout/icons-title-bar/chawpick-txt.svg");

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

    pub(super) fn show(&mut self, ui: &mut Ui, language: Language, recent: &[PathBuf]) -> Option<ProjectAction> {
        self.show_with(ui, language, recent, move || {
            rfd::FileDialog::new()
                .set_title(language.text(Text::OpenFolder))
                .pick_folder()
        })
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
        let dim = ui
            .ctx()
            .animate_bool_with_time(ui.scope_id().with("folder_hover"), dragging, duration);
        if dragging {
            ui.painter().rect_filled(
                ui.available_rect_before_wrap(),
                0.,
                Color32::from_black_alpha((38. * dim).round() as u8),
            );
        }
        egui::ScrollArea::vertical()
            .id_salt("welcome")
            .min_scrolled_height(1.)
            .show(ui, |ui| {
                if matches!(self.picker, picker::Picker::Waiting(_)) {
                    ui.disable();
                }
                let area = ui.available_rect_before_wrap();
                let width = content_width(area);
                let button = self.header(ui, language);
                if ui.is_enabled() && std::mem::take(&mut self.restore_focus) {
                    button.request_focus();
                }
                if button.clicked() && dropped.is_none() && !dragging {
                    self.restore_focus = !button.clicked_by(egui::PointerButton::Primary);
                    self.drops = app_window::FileDrops::default();
                    self.picker.start(ui.ctx(), pick);
                }
                let mut list = ui.available_rect_before_wrap();
                list.set_width(width);
                list.set_center(pos2(area.center().x, list.center().y));
                ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                    if dragging {
                        drop_zone::show(ui, language);
                        return None;
                    }
                    if matches!(self.picker, picker::Picker::Failed) {
                        ui.colored_label(Palette::of(ui.ctx()).danger, language.text(Text::FolderOpenFailed));
                    }
                    dropped.or(recent_projects::show(ui, language, recent))
                })
                .inner
            })
            .inner
    }

    fn header(&mut self, ui: &mut Ui, language: Language) -> Response {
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
        let button_width = (text_width + 62.).max(166.).min(width);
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
        let top = area.top() + (area.height() * 0.15).min((area.height() - height - 100.).max(0.) * 0.5);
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
        let accent = Accent::of(ui.ctx());
        ui.painter()
            .rect_stroke(button, theme::BUTTON_RADIUS, (2., accent), StrokeKind::Inside);
        let icon = if button_width >= text_width + 44. { 28. } else { 0. };
        let text = single_line(ui, label, font, palette.foreground, button_width - icon - 12.);
        let center = button.center() + vec2(icon * 0.5, 0.);
        let origin = center - text.size() * 0.5;
        if icon > 0. {
            folder(ui, pos2(origin.x - 18., center.y), accent);
        }
        let response = if text.elided {
            response.on_hover_text(label)
        } else {
            response
        };
        ui.painter().galley(origin, text, palette.foreground);
        let mut divider = top + height + 20.;
        if self.file_drop {
            let label = language.text(Text::DropFolderHint);
            let font = egui::TextStyle::Body.resolve(ui.style());
            let mut job = egui::text::LayoutJob::simple(label.into(), font, palette.muted, button.width());
            job.halign = egui::Align::Center;
            let hint = ui.painter().layout_job(job);
            let origin = button.center_bottom() + vec2(0., 7.);
            divider = divider.max(origin.y + hint.size().y + 18.);
            ui.interact(
                Rect::from_center_size(origin + vec2(0., hint.size().y / 2.), hint.size()),
                ui.scope_id().with("drop_hint"),
                Sense::hover(),
            )
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
            ui.painter().galley(origin, hint, palette.muted);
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
    let accent = Accent::of(ui.ctx());
    if response.hovered() || response.has_focus() {
        let alpha = if response.is_pointer_button_down_on() {
            0.24
        } else {
            0.14
        };
        ui.painter()
            .rect_filled(rect, theme::BUTTON_RADIUS, accent.gamma_multiply(alpha));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.),
            theme::BUTTON_RADIUS,
            (theme::FOCUS_RING, accent),
            StrokeKind::Inside,
        );
    }
    response
}

fn folder(ui: &Ui, center: egui::Pos2, color: Color32) {
    let path = [(-9., -7.), (-3., -7.), (0., -4.), (9., -4.), (9., 7.), (-9., 7.)];
    ui.painter().add(egui::Shape::closed_line(
        path.into_iter().map(|(x, y)| center + vec2(x, y)).collect(),
        (2., color),
    ));
}

#[cfg(test)]
mod tests;
