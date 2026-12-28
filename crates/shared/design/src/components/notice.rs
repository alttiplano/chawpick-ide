//! Reusable notification card surface, semantic styling and iconography.

use egui::epaint::RectShape;
use egui::{
    Align, Color32, ColorImage, Context, CursorIcon, Frame, Id, Layout, Margin, Pos2, Rect, Response, RichText, Role,
    Sense, Shape, Stroke, StrokeKind, TextStyle, TextureHandle, TextureId, TextureOptions, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};

use super::svg;
use crate::theme::{Accent, Palette};

pub const NOTICE_RADIUS: u8 = 11;
pub const NOTICE_INSET: Margin = Margin::symmetric(16, 14);
pub const NOTICE_DISMISS_INSET: Margin = Margin::symmetric(16, 11);
pub const NOTICE_ICON_SIZE: f32 = 18.0;
pub const NOTICE_TINT: f32 = 0.16;
pub const NOTICE_OFFSET: Vec2 = vec2(-16.0, -42.0);
pub const NOTICE_CARD_WIDTH: f32 = 360.0;
pub const NOTICE_COMPACT_HEIGHT: f32 = 46.0;
pub const NOTICE_MIN_CONTENT_WIDTH: f32 = 220.0;
pub const NOTICE_GROUP_INSET: i8 = 12;
pub const NOTICE_GROUP_RADIUS: u8 = 14;
pub const NOTICE_GROUP_GAP: f32 = 8.0;
pub const NOTICE_GROUP_BORDER_ALPHA: f32 = 0.32;

const ICON_GAP: f32 = 10.0;
const ACTION_GAP: f32 = 10.0;
const DISMISS_GAP: f32 = 8.0;
const DISMISS_SIZE: f32 = 24.0;
const DISMISS_ICON_SIZE: f32 = 14.0;
const PROGRESS_HEIGHT: f32 = 3.0;

const WIFI_OFF_SVG: &str = app_assets::icon!("notifications/wifi-off.svg");
const RECONNECT_SVG: &str = app_assets::icon!("notifications/reconnect.svg");
const DOWNLOAD_SVG: &str = app_assets::icon!("notifications/download.svg");
const CHECK_CIRCLE_SVG: &str = app_assets::icon!("notifications/check-circle.svg");
const ERROR_SVG: &str = app_assets::icon!("notifications/error.svg");
const INFO_SVG: &str = app_assets::icon!("notifications/info.svg");
const CLOSE_SVG: &str = app_assets::icon!("notifications/close.svg");

// ----------------------------- MARK: Semantic tone and icons

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeTone {
    Info,
    Success,
    Error,
}

impl NoticeTone {
    /// Semantic notification color, always independent of the user's selected accent.
    pub const fn color(self, palette: &Palette) -> Color32 {
        match self {
            Self::Info => palette.info,
            Self::Success => palette.success,
            Self::Error => palette.danger,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeIcon {
    WifiOff,
    Reconnect,
    Download,
    CheckCircle,
    Error,
    Info,
}

impl NoticeIcon {
    const fn source(self) -> &'static str {
        match self {
            Self::WifiOff => WIFI_OFF_SVG,
            Self::Reconnect => RECONNECT_SVG,
            Self::Download => DOWNLOAD_SVG,
            Self::CheckCircle => CHECK_CIRCLE_SVG,
            Self::Error => ERROR_SVG,
            Self::Info => INFO_SVG,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoticeWidth {
    Fixed(f32),
    Content { min: f32, max: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoticeResponse {
    pub action_clicked: bool,
    pub dismissed: bool,
    pub rect: Rect,
    pub dismiss_id: Option<Id>,
}

impl Default for NoticeResponse {
    fn default() -> Self {
        Self {
            action_clicked: false,
            dismissed: false,
            rect: Rect::NOTHING,
            dismiss_id: None,
        }
    }
}

// ----------------------------- MARK: Notification card

pub struct NoticeCard<'a> {
    pub tone: NoticeTone,
    pub icon: NoticeIcon,
    pub message: &'a str,
    pub detail: Option<&'a str>,
    pub action: Option<&'a str>,
    pub dismiss_label: Option<&'a str>,
    pub progress: Option<f32>,
    pub width: NoticeWidth,
}

impl<'a> NoticeCard<'a> {
    pub fn new(tone: NoticeTone, icon: NoticeIcon, message: &'a str) -> Self {
        Self {
            tone,
            icon,
            message,
            detail: None,
            action: None,
            dismiss_label: None,
            progress: None,
            width: NoticeWidth::Fixed(NOTICE_CARD_WIDTH),
        }
    }

    pub fn detail(mut self, detail: Option<&'a str>) -> Self {
        self.detail = detail;
        self
    }

    pub fn action(mut self, action: Option<&'a str>) -> Self {
        self.action = action;
        self
    }

    pub fn dismiss_label(mut self, label: Option<&'a str>) -> Self {
        self.dismiss_label = label;
        self
    }

    pub fn progress(mut self, progress: Option<f32>) -> Self {
        self.progress = progress;
        self
    }

    pub fn width(mut self, width: NoticeWidth) -> Self {
        self.width = width;
        self
    }

    pub fn show(self, ui: &mut Ui) -> NoticeResponse {
        let palette = Palette::of(ui.ctx());
        let tone_color = self.tone.color(palette);
        let inset = if self.dismiss_label.is_some() {
            NOTICE_DISMISS_INSET
        } else {
            NOTICE_INSET
        };
        let fade = fade_texture(ui.ctx());

        let (fixed_width, content_min) = match self.width {
            NoticeWidth::Fixed(w) => (Some(w), None),
            NoticeWidth::Content { min, max } => {
                if self.detail.is_none() && self.progress.is_none() {
                    let natural = self.measure_single_row(ui, inset);
                    if natural <= max {
                        (None, Some(min.min(max)))
                    } else {
                        (Some(max), None)
                    }
                } else {
                    (Some(max), None)
                }
            }
        };

        let background = ui.painter().add(Shape::Noop);
        let mut action_clicked = false;
        let mut dismissed = false;
        let mut dismiss_id = None;

        let frame_resp = Frame::NONE.inner_margin(inset).show(ui, |ui| {
            if let Some(target_width) = fixed_width {
                let inner_w = (target_width - inset.sum().x).max(60.0);
                let (act, dis, d_id) = self.show_fixed(ui, inner_w, palette, tone_color);
                action_clicked = act;
                dismissed = dis;
                dismiss_id = d_id;
            } else {
                let min_inner = (content_min.unwrap_or(0.0) - inset.sum().x).max(0.0);
                let (act, dis, d_id) = self.show_content_row(ui, min_inner, palette, tone_color);
                action_clicked = act;
                dismissed = dis;
                dismiss_id = d_id;
            }
        });

        let rect = frame_resp.response.rect;
        paint_card_surface(ui, background, rect, palette, tone_color, fade);

        NoticeResponse {
            action_clicked,
            dismissed,
            rect,
            dismiss_id,
        }
    }

    /// A fixed-height row for lists. Reserve space for actions before truncating text.
    pub fn show_compact(self, ui: &mut Ui) -> NoticeResponse {
        let palette = Palette::of(ui.ctx());
        let color = self.tone.color(palette);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), NOTICE_COMPACT_HEIGHT), Sense::hover());
        let slot = ui.painter().add(Shape::Noop);
        paint_card_surface(ui, slot, rect, palette, color, fade_texture(ui.ctx()));

        let row = rect.shrink2(vec2(f32::from(NOTICE_DISMISS_INSET.left), 0.0));
        let mut body = row;
        body.min.x += NOTICE_ICON_SIZE + ICON_GAP;
        if self.dismiss_label.is_some() {
            body.max.x -= DISMISS_GAP + DISMISS_SIZE;
        }
        let mut action_clicked = false;
        let mut reveal = false;
        if let Some(label) = self.action {
            let mut actions = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            let action = notice_action_link(&mut actions, label, palette);
            body.max.x = action.rect.left() - ACTION_GAP;
            action_clicked = action.clicked();
            reveal = action.gained_focus();
        }
        if let Some(progress) = self.progress {
            let bar = Rect::from_min_size(
                pos2(body.left(), body.bottom() - 6.0),
                vec2(body.width(), PROGRESS_HEIGHT),
            );
            paint_progress(ui, bar, progress, palette, color);
            body.max.y -= 6.0;
        }
        let mut text = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body)
                .layout(Layout::top_down(Align::LEFT)),
        );
        text.spacing_mut().item_spacing.y = 0.0;
        let detail_height = self.detail.map_or(0.0, |_| text.text_style_height(&TextStyle::Small));
        let height = text.text_style_height(&TextStyle::Body) + detail_height;
        text.add_space(((body.height() - height) * 0.5).max(0.0));
        reveal |= compact_label(&mut text, RichText::new(self.message).color(palette.foreground)).gained_focus();
        if let Some(detail) = self.detail {
            reveal |= compact_label(&mut text, RichText::new(detail).small().color(palette.muted)).gained_focus();
        }

        let dismiss = self.row_controls(ui, row, palette, color);
        if reveal || dismiss.as_ref().is_some_and(Response::gained_focus) {
            ui.scroll_to_rect(rect, None);
        }
        NoticeResponse {
            action_clicked,
            dismissed: dismiss.as_ref().is_some_and(Response::clicked),
            dismiss_id: dismiss.map(|r| r.id),
            rect,
        }
    }

    fn measure_single_row(&self, ui: &Ui, inset: Margin) -> f32 {
        let font = TextStyle::Body.resolve(ui.style());
        let msg_w = ui
            .painter()
            .layout_no_wrap(self.message.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x;
        let action_w = self.action.map_or(0.0, |label| {
            ACTION_GAP
                + ui.painter()
                    .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
                    .size()
                    .x
        });
        let dismiss_w = if self.dismiss_label.is_some() {
            DISMISS_GAP + DISMISS_SIZE
        } else {
            0.0
        };
        inset.sum().x + NOTICE_ICON_SIZE + ICON_GAP + msg_w + action_w + dismiss_w + 4.0
    }

    fn show_content_row(
        &self,
        ui: &mut Ui,
        min_inner_w: f32,
        palette: &Palette,
        tone_color: Color32,
    ) -> (bool, bool, Option<Id>) {
        let mut action_clicked = false;
        let mut dismissed = false;
        let mut dismiss_id = None;
        if min_inner_w > 0.0 {
            ui.set_min_width(min_inner_w);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (icon_rect, _) = ui.allocate_exact_size(vec2(NOTICE_ICON_SIZE, NOTICE_ICON_SIZE), Sense::hover());
            paint_notice_icon(ui, self.icon, icon_rect, tone_color);
            ui.add_space(ICON_GAP);
            ui.label(RichText::new(self.message).color(palette.foreground));
            if let Some(action) = self.action {
                ui.add_space(ACTION_GAP);
                action_clicked = notice_action_link(ui, action, palette).clicked();
            }
            if let Some(label) = self.dismiss_label {
                ui.add_space(DISMISS_GAP);
                let resp = ui
                    .with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (rect, resp) = ui.allocate_exact_size(vec2(DISMISS_SIZE, DISMISS_SIZE), Sense::click());
                        paint_dismiss_button(ui, rect, &resp, label, palette);
                        resp
                    })
                    .inner;
                dismissed = resp.clicked();
                dismiss_id = Some(resp.id);
            }
        });
        (action_clicked, dismissed, dismiss_id)
    }

    fn show_fixed(
        &self,
        ui: &mut Ui,
        inner_w: f32,
        palette: &Palette,
        tone_color: Color32,
    ) -> (bool, bool, Option<Id>) {
        let min_row_h = if self.dismiss_label.is_some() {
            DISMISS_SIZE
        } else {
            NOTICE_ICON_SIZE
        };
        let left_w = NOTICE_ICON_SIZE + ICON_GAP;
        let right_w = if self.dismiss_label.is_some() {
            DISMISS_GAP + DISMISS_SIZE
        } else {
            0.0
        };
        let body_w = (inner_w - left_w - right_w).max(40.0);

        let font = TextStyle::Body.resolve(ui.style());
        let msg_w = ui
            .painter()
            .layout_no_wrap(self.message.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x;
        let inline_action = self.action.is_some_and(|label| {
            let act_w = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x;
            msg_w + ACTION_GAP + act_w + 2.0 <= body_w
        });
        let single_line = self.detail.is_none()
            && self.progress.is_none()
            && msg_w + 2.0 <= body_w
            && (self.action.is_none() || inline_action);

        let origin = ui.cursor().min;
        let mut action_clicked = false;

        let body_top_pad = if single_line {
            let line_h = ui.text_style_height(&TextStyle::Body);
            ((min_row_h - line_h) * 0.5).max(0.0)
        } else {
            0.0
        };

        let body_rect = Rect::from_min_size(
            origin + vec2(left_w, body_top_pad),
            vec2(body_w, ui.available_height().max(min_row_h)),
        );
        let mut body_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        body_ui.spacing_mut().item_spacing.y = 4.0;
        if inline_action {
            body_ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = ACTION_GAP;
                ui.label(RichText::new(self.message).color(palette.foreground));
                if let Some(action) = self.action {
                    action_clicked = notice_action_link(ui, action, palette).clicked();
                }
            });
        } else {
            body_ui.add(egui::Label::new(RichText::new(self.message).color(palette.foreground)).wrap());
            if let Some(detail) = self.detail {
                body_ui.add(egui::Label::new(RichText::new(detail).small().color(palette.muted)).wrap());
            }
            if let Some(action) = self.action {
                action_clicked = notice_action_link(&mut body_ui, action, palette).clicked();
            }
        }
        if let Some(progress) = self.progress {
            let (bar, _) = body_ui.allocate_exact_size(vec2(body_w, PROGRESS_HEIGHT), Sense::hover());
            paint_progress(&body_ui, bar, progress, palette, tone_color);
        }

        let used_h = (body_ui.min_rect().bottom() - origin.y).max(min_row_h);
        let row_rect = Rect::from_min_size(origin, vec2(inner_w, used_h));
        ui.advance_cursor_after_rect(row_rect);

        let dismiss = self.row_controls(ui, row_rect, palette, tone_color);
        (
            action_clicked,
            dismiss.as_ref().is_some_and(Response::clicked),
            dismiss.map(|r| r.id),
        )
    }

    fn row_controls(&self, ui: &Ui, row_rect: Rect, palette: &Palette, tone_color: Color32) -> Option<Response> {
        let icon_rect = Rect::from_center_size(
            pos2(row_rect.left() + NOTICE_ICON_SIZE * 0.5, row_rect.center().y),
            vec2(NOTICE_ICON_SIZE, NOTICE_ICON_SIZE),
        );
        paint_notice_icon(ui, self.icon, icon_rect, tone_color);

        if let Some(label) = self.dismiss_label {
            let btn_rect = Rect::from_center_size(
                pos2(row_rect.right() - DISMISS_SIZE * 0.5, row_rect.center().y),
                vec2(DISMISS_SIZE, DISMISS_SIZE),
            );
            let id = ui.make_persistent_id(label).with("notice_dismiss");
            let resp = ui.interact(btn_rect, id, Sense::click());
            paint_dismiss_button(ui, btn_rect, &resp, label, palette);
            Some(resp)
        } else {
            None
        }
    }
}

fn compact_label(ui: &mut Ui, text: RichText) -> Response {
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        ui.available_width(),
        TextStyle::Body,
    );
    let elided = galley.elided;
    let mut label = egui::Label::new(galley.clone());
    if elided {
        label = label.sense(Sense::focusable_noninteractive());
    }
    let response = ui.add(label);
    if elided && response.has_focus() && !response.hovered() && ui.is_rect_visible(response.rect) {
        response.show_tooltip_text(galley.text());
    }
    response
}

fn paint_progress(ui: &Ui, bar: Rect, progress: f32, palette: &Palette, tone_color: Color32) {
    let fraction = progress.clamp(0.0, 1.0);
    let radius = PROGRESS_HEIGHT * 0.5;
    ui.painter()
        .rect_filled(bar, radius, palette.muted.gamma_multiply(0.24));
    if fraction > 0.0 {
        let filled = Rect::from_min_size(bar.min, vec2(bar.width() * fraction, bar.height()));
        ui.painter().rect_filled(filled, radius, tone_color);
    }
}

// ----------------------------- MARK: Shared container and controls

/// Outer frame of the notification center.
pub fn group_frame(ui: &Ui) -> Frame {
    let palette = Palette::of(ui.ctx());
    Frame::popup(ui.style())
        .fill(palette.background)
        .corner_radius(NOTICE_GROUP_RADIUS)
        .stroke((1.0, palette.muted.gamma_multiply(NOTICE_GROUP_BORDER_ALPHA)))
        .inner_margin(NOTICE_GROUP_INSET)
}

fn notice_action_link(ui: &mut Ui, label: &str, palette: &Palette) -> Response {
    ui.scope(|ui| {
        let next = ui.next_auto_id();
        let active = ui
            .ctx()
            .read_response(next)
            .is_some_and(|r| r.hovered() || r.has_focus() || r.is_pointer_button_down_on());
        if !active {
            ui.visuals_mut().hyperlink_color = palette.muted;
        }
        let response = ui.link(label);
        if response.has_focus() && !response.hovered() {
            ui.painter().line_segment(
                [response.rect.left_bottom(), response.rect.right_bottom()],
                Stroke::new(1.0, Accent::of(ui.ctx())),
            );
        }
        response
    })
    .inner
}

fn paint_dismiss_button(ui: &Ui, rect: Rect, response: &Response, label: &str, palette: &Palette) {
    let response = response.clone().on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let pressed = response.is_pointer_button_down_on();
    let highlight_rect = rect.shrink(1.0);
    let color = if pressed {
        ui.painter().rect_filled(highlight_rect, 5.0, palette.control_pressed);
        palette.foreground
    } else if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(highlight_rect, 5.0, palette.control_hover);
        if response.has_focus() {
            ui.painter().rect_stroke(
                highlight_rect,
                5.0,
                Stroke::new(1.0, Accent::of(ui.ctx())),
                StrokeKind::Inside,
            );
        }
        palette.foreground
    } else {
        palette.muted
    };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(DISMISS_ICON_SIZE, DISMISS_ICON_SIZE));
    paint_svg_cached(ui, CLOSE_SVG, 16.0, "notice_close", icon_rect, color);
}

fn paint_card_surface(
    ui: &Ui,
    slot: egui::layers::ShapeIdx,
    rect: Rect,
    palette: &Palette,
    tone_color: Color32,
    fade: TextureId,
) {
    let uv = Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0));
    let tint = RectShape::filled(rect, NOTICE_RADIUS, tone_color.gamma_multiply(NOTICE_TINT)).with_texture(fade, uv);
    ui.painter().set(
        slot,
        Shape::Vec(vec![
            Shape::rect_filled(rect, NOTICE_RADIUS, palette.background),
            tint.into(),
        ]),
    );
}

// ----------------------------- MARK: Cached textures

fn fade_texture(ctx: &Context) -> TextureId {
    let id = Id::unique("notice_fade");
    if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return handle.id();
    }
    let pixels = vec![Color32::WHITE, Color32::TRANSPARENT];
    let handle = ctx.load_texture("notice_fade", ColorImage::new([2, 1], pixels), TextureOptions::LINEAR);
    let tex_id = handle.id();
    ctx.data_mut(|d| d.insert_temp(id, handle));
    tex_id
}

pub fn paint_notice_icon(ui: &Ui, icon: NoticeIcon, rect: Rect, tint: Color32) {
    paint_svg_cached(ui, icon.source(), 18.0, icon, rect, tint);
}

fn paint_svg_cached(
    ui: &Ui,
    source: &str,
    view_side: f32,
    key: impl std::hash::Hash + std::fmt::Debug,
    rect: Rect,
    tint: Color32,
) {
    let pixels = (rect.width() * ui.pixels_per_point()).round().clamp(1.0, 192.0) as usize;
    let id = Id::unique(("notice_svg", key, pixels));
    let texture = ui
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(id))
        .filter(|t| t.resolution()[0] == pixels)
        .unwrap_or_else(|| {
            let image =
                svg::render(source, pixels as f32 / view_side).expect("bundled notification SVG should render cleanly");
            let handle = ui.ctx().load_texture("notice_icon", image, TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    ui.painter()
        .image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), tint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput, Rgba, Theme};

    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let linear = Rgba::from(color);
            0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn semantic_tones_stay_independent_of_user_accent() {
        let ctx = Context::default();
        for theme in [Theme::Dark, Theme::Light] {
            ctx.set_theme(theme);
            let expected_info = Accent::Blue.color(theme);
            let palette = Palette::for_theme(theme);
            for accent in [Accent::Blue, Accent::Orange, Accent::Green] {
                accent.apply(&ctx);
                assert_eq!(NoticeTone::Info.color(Palette::of(&ctx)), expected_info);
                assert_eq!(NoticeTone::Success.color(Palette::of(&ctx)), palette.success);
                assert_eq!(NoticeTone::Error.color(Palette::of(&ctx)), palette.danger);
                assert!(contrast(accent.color(theme), accent.on_color(theme)) >= 4.5);
            }
        }
    }

    #[test]
    fn bundled_notification_svgs_render_at_all_scales() {
        let all = [
            (WIFI_OFF_SVG, 18.0),
            (RECONNECT_SVG, 18.0),
            (DOWNLOAD_SVG, 18.0),
            (CHECK_CIRCLE_SVG, 18.0),
            (ERROR_SVG, 18.0),
            (INFO_SVG, 18.0),
            (CLOSE_SVG, 16.0),
        ];
        for (source, side) in all {
            for scale in [1.0_f32, 1.5, 2.0] {
                let image = svg::render(source, scale).expect("valid notification SVG");
                let expected = (side * scale).round() as usize;
                assert_eq!(image.resolution(), [expected, expected]);
                assert!(image.pixels().iter().any(|p| p.a() > 200));
            }
        }
    }

    #[test]
    fn fixed_notice_card_wraps_long_text_without_clipping_dismiss_or_action() {
        let ctx = Context::default();
        ctx.set_theme(Theme::Dark);
        let mut resp = NoticeResponse::default();
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 400.0))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    resp = NoticeCard::new(
                        NoticeTone::Error,
                        NoticeIcon::Error,
                        "A very long translated error notification message that must wrap cleanly to a second line",
                    )
                    .detail(Some("Check disk space and folder permissions."))
                    .action(Some("Try again"))
                    .dismiss_label(Some("Dismiss save error"))
                    .progress(Some(0.64))
                    .width(NoticeWidth::Fixed(300.0))
                    .show(ui);
                });
            },
        );
        out.drop_without_applying_deltas();
        assert!((resp.rect.width() - 300.0).abs() <= 1.0);
        assert!(resp.rect.height() > 54.0);
        assert!(resp.dismiss_id.is_some());
    }

    #[test]
    fn dismiss_button_triggers_on_click_while_card_body_stays_non_clickable() {
        let ctx = Context::default();
        let run = |events: Vec<Event>| {
            let mut result = NoticeResponse::default();
            let out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        result = NoticeCard::new(NoticeTone::Error, NoticeIcon::WifiOff, "No internet connection")
                            .dismiss_label(Some("Dismiss No internet connection"))
                            .width(NoticeWidth::Fixed(NOTICE_CARD_WIDTH))
                            .show(ui);
                    });
                },
            );
            out.drop_without_applying_deltas();
            result
        };
        let rect = run(vec![]).rect;
        // Clicking the middle of the card does not dismiss it.
        let middle = rect.center();
        for pressed in [true, false] {
            let r = run(vec![
                Event::PointerMoved(middle),
                Event::PointerButton {
                    pos: middle,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            assert!(!r.dismissed && !r.action_clicked);
        }
        // Clicking the dismiss button on the right dismisses it.
        let dismiss_pos = pos2(
            rect.right() - f32::from(NOTICE_DISMISS_INSET.right) - DISMISS_SIZE * 0.5,
            rect.center().y,
        );
        run(vec![
            Event::PointerMoved(dismiss_pos),
            Event::PointerButton {
                pos: dismiss_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let released = run(vec![Event::PointerButton {
            pos: dismiss_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(released.dismissed);
    }
}
