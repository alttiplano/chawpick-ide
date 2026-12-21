use app_i18n::{Language, Text};
use app_settings::ThemeChoice;
use eframe::egui::emath::GuiRounding;
use eframe::egui::epaint::TextShape;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use super::{Progress, reveal, smooth};
use crate::theme::{self, Palette};

pub(super) struct Metrics {
    pub(super) top: f32,
    first_row: f32,
    center: f32,
    width: f32,
    pub(super) scale: f32,
    pub(super) logo: bool,
}

impl Metrics {
    pub(super) fn new(column: Rect, expand: f32) -> Self {
        let logo = column.height() >= 228.0;
        let height = if logo { 330.0 } else { 246.0 };
        let scale = (column.width() / 530.0).min(column.height() / height).clamp(0.54, 1.0);
        let list_gap = if logo { theme::WAITING_LIST_GAP } else { 56.0 };
        let gap = egui::lerp(theme::WAITING_SPINNER_GAP..=list_gap, expand);
        let offset = if logo { 16.0..=98.0 } else { 42.0..=111.0 };
        let top = column.center().y - egui::lerp(offset, expand) * scale;
        Self {
            top,
            first_row: top + (40.0 + gap) * scale,
            center: column.center().x,
            width: (theme::WAITING_WIDTH * scale).min(column.width()),
            scale,
            logo,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Reopen {
    pub(super) progress: f32,
    pub(super) enabled: bool,
    pub(super) animate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    None,
    RetryVoice,
    ReopenBrowser,
}

pub(super) struct Status {
    pub(super) language: Language,
    pub(super) theme: ThemeChoice,
    pub(super) voice: &'static str,
    pub(super) progress: Progress,
    pub(super) voice_check: f32,
    pub(super) notice: bool,
    pub(super) reopen: Option<Reopen>,
}

impl Status {
    pub(super) fn draw(
        &self,
        ui: &mut Ui,
        column: Rect,
        palette: &Palette,
        m: &Metrics,
        elapsed: f32,
        spin: f32,
    ) -> Action {
        let mut action = Action::None;
        let text = |key| self.language.text(key);
        let (title, subtitle, voice_percent) = match self.progress {
            Progress::Failed(Text::VoiceFailed) => (Text::PreparingWorkspace, Text::VoiceFailed, None),
            Progress::Failed(reason) => (Text::VoiceFailed, reason, None),
            Progress::Browser { .. } => (Text::WaitingForBrowser, Text::FinishInBrowser, None),
            Progress::SignedIn {
                voice_percent: Some(percent),
            } => (Text::PreparingWorkspace, Text::EditorWillOpen, Some(percent)),
            Progress::SignedIn { voice_percent: None } => (Text::SetupReady, Text::OpeningEditor, None),
        };
        let scale = m.scale;
        let mut painter = ui.painter().clone();
        let header_opacity = if self.progress.signed_in() {
            reveal(elapsed, 0.14)
        } else {
            smooth((elapsed - theme::START_EXIT_WAITING_START) / 0.27)
        };
        painter.set_opacity(header_opacity);
        let title_rect = painter.text(
            pos2(m.center, m.top),
            Align2::CENTER_CENTER,
            text(title),
            FontId::proportional(theme::WAITING_TITLE * scale),
            palette.foreground,
        );
        ui.interact(title_rect, ui.scope_id().with("waiting_title"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Heading, true, text(title)));
        let subtitle = if self.notice { Text::LinkCopied } else { subtitle };
        let subtitle = self.language.text_with(subtitle, &[("app", app_brand::DISPLAY_NAME)]);
        let subtitle_rect = painter.text(
            pos2(m.center, m.top + 40.0 * scale),
            Align2::CENTER_CENTER,
            &subtitle,
            FontId::proportional(theme::WAITING_TEXT * scale),
            palette.hover,
        );
        ui.interact(subtitle_rect, ui.scope_id().with("waiting_subtitle"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Label, true, subtitle.as_str()));

        if !self.progress.signed_in() {
            let label = text(Text::SessionPending);
            let font = FontId::proportional(theme::WAITING_TEXT * scale);
            let galley = painter.layout_no_wrap(label.to_owned(), font, palette.muted);
            let radius = theme::WAITING_ICON * scale / 2.0;
            let gap = 12.0 * scale;
            let width = radius * 2.0 + gap + galley.size().x;
            let rect = Rect::from_center_size(pos2(m.center, m.first_row), vec2(width, galley.size().y));
            let spinner_opacity = smooth((elapsed - (theme::START_EXIT_WAITING_START + 0.10)) / 0.25);
            painter.set_opacity(spinner_opacity);
            Icon::Spinner(spin).paint(&painter, pos2(rect.left() + radius, m.first_row), radius, palette);
            painter.galley(rect.right_top() - vec2(galley.size().x, 0.0), galley, palette.muted);
            ui.interact(rect, ui.scope_id().with("pending_session"), Sense::hover())
                .widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
            return match self.reopen {
                Some(reopen) => self.draw_reopen_button(ui, column, palette, m, reopen, spin),
                None => Action::None,
            };
        }

        let choice = match self.theme {
            ThemeChoice::System => Text::SystemTheme,
            ThemeChoice::Dark => Text::DarkTheme,
            ThemeChoice::Light => Text::LightTheme,
        };
        let voice = self.language.text_with(Text::SetupVoice, &[("voice", self.voice)]);
        let transfer = voice_percent.map(|percent| {
            self.language
                .text_with(Text::VoiceDownloading, &[("percent", &percent.to_string())])
        });
        let check = |index: usize| {
            let age = elapsed - theme::WAITING_REVEAL[index] - theme::WAITING_CHECK_DELAY;
            Icon::Check((age / theme::WAITING_CHECK_DRAW).clamp(0.0, 1.0))
        };
        let rows = [
            (text(Text::SetupSession), text(Text::SessionReady), check(0)),
            (text(Text::SetupLanguage), text(Text::LanguageName), check(1)),
            (text(Text::SetupTheme), text(choice), check(2)),
            (
                voice.as_str(),
                if matches!(self.progress, Progress::Failed(_)) {
                    text(Text::TryAgain)
                } else {
                    transfer.as_deref().unwrap_or(text(Text::VoiceReady))
                },
                if transfer.is_some() {
                    Icon::Spinner(spin)
                } else {
                    Icon::Check(self.voice_check)
                },
            ),
        ];
        let left = m.center - m.width / 2.0;
        let font = FontId::proportional(theme::WAITING_TEXT * scale);
        for (i, (label, value, icon)) in rows.into_iter().enumerate() {
            let age = elapsed - theme::WAITING_REVEAL[i];
            let progress = smooth(age / theme::WAITING_ROW_FADE);
            let y = m.first_row + i as f32 * theme::WAITING_ROW * scale;
            let rect = Rect::from_center_size(pos2(m.center, y), vec2(m.width, theme::WAITING_ROW * scale));
            ui.interact(rect, ui.scope_id().with(("setup", i)), Sense::hover())
                .widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{label} · {value}")));
            if progress <= 0.0 {
                continue;
            }
            let mut row = ui.painter().clone();
            row.set_opacity(progress);
            let y = y + (1.0 - progress) * theme::WAITING_ROW_RISE * scale;
            let radius = theme::WAITING_ICON * scale / 2.0;
            let failed = i == 3 && matches!(self.progress, Progress::Failed(_));
            if failed {
                row.text(
                    pos2(left + radius, y),
                    Align2::CENTER_CENTER,
                    "!",
                    font.clone(),
                    palette.foreground,
                );
                if progress >= 1.0 {
                    let button =
                        Rect::from_center_size(pos2(rect.right() - 68.0 * scale, y), vec2(136.0 * scale, 32.0 * scale));
                    if ui
                        .put(button, egui::Button::new(egui::RichText::new(value).font(font.clone())))
                        .clicked()
                    {
                        action = Action::RetryVoice;
                    }
                }
            } else {
                icon.paint(&row, pos2(left + radius, y), radius, palette);
            }
            for (text, anchor, x) in [
                (label, Align2::LEFT_CENTER, left + 50.0 * scale),
                (value, Align2::RIGHT_CENTER, rect.right()),
            ] {
                if failed && anchor == Align2::RIGHT_CENTER {
                    continue;
                }
                let galley = row.layout_no_wrap(text.to_owned(), font.clone(), palette.foreground);
                let origin = anchor.anchor_size(pos2(x, y), galley.size()).min;
                let shape = TextShape::new(origin, galley, palette.foreground);
                fade_text(ui.painter(), shape, progress, scale);
            }
        }
        action
    }

    fn draw_reopen_button(
        &self,
        ui: &mut Ui,
        column: Rect,
        palette: &Palette,
        m: &Metrics,
        reopen: Reopen,
        spin: f32,
    ) -> Action {
        let scale = m.scale;
        let ppp = ui.pixels_per_point();
        let ring = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;
        let height = (theme::WAITING_REOPEN_HEIGHT * scale).round_to_pixels(ppp);
        let font = FontId::proportional(theme::TEXT_SIZE * scale);
        let ready_text = self.language.text(Text::ReopenBrowser);
        let busy_text = self.language.text(Text::OpeningBrowser);
        let label = if reopen.enabled { ready_text } else { busy_text };

        let pad = theme::WAITING_REOPEN_PADDING * scale;
        let icon = theme::WAITING_REOPEN_ICON * scale;
        let icon_gap = theme::WAITING_REOPEN_ICON_GAP * scale;
        let measure = |text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), palette.foreground)
                .size()
                .x
        };
        // Keep a stable width between the ready and cooldown labels so the pill never jumps.
        let text_room = measure(ready_text).max(measure(busy_text));
        let max_width = (column.width() - 2.0 * ring).max(1.0);
        let width = (text_room + icon + icon_gap + 2.0 * pad).min(max_width);

        let rise = (1.0 - reopen.progress) * theme::WAITING_REOPEN_RISE * scale;
        let max_y = column.bottom() - height / 2.0 - ring;
        let min_y = m.first_row + theme::WAITING_ICON * scale / 2.0 + height / 2.0 + 10.0 * scale;
        let y = (m.first_row + theme::WAITING_REOPEN_GAP * scale).clamp(min_y.min(max_y), max_y) + rise;
        let rect = Rect::from_center_size(pos2(m.center, y), vec2(width, height)).round_to_pixels(ppp);

        let id = ui.scope_id().with("reopen_browser");
        let focused = ui.memory(|mem| mem.has_focus(id));
        let clickable = reopen.enabled && (reopen.progress > 0.001 || focused);
        let sense = if clickable { Sense::click() } else { Sense::hover() };
        let mut response = ui.interact(rect, id, sense);
        if clickable {
            response = response.on_hover_cursor(CursorIcon::PointingHand);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled() && reopen.enabled, label));

        let alpha = if response.has_focus() { 1.0 } else { reopen.progress };
        if alpha <= 0.001 || !ui.is_rect_visible(rect.expand(ring)) {
            return if clickable && response.clicked() {
                Action::ReopenBrowser
            } else {
                Action::None
            };
        }

        let hovered = clickable && response.hovered();
        let pressed = clickable && response.is_pointer_button_down_on();
        let (fill, border, ink) = if !reopen.enabled {
            (
                palette.playback_fill.gamma_multiply(0.65 * alpha),
                palette.playback_border.gamma_multiply(alpha),
                palette.faded.gamma_multiply(0.8 * alpha),
            )
        } else if pressed {
            (
                palette.background.blend(palette.control_pressed).gamma_multiply(alpha),
                palette.muted.gamma_multiply(0.55 * alpha),
                palette.foreground.gamma_multiply(alpha),
            )
        } else if hovered || response.has_focus() {
            (
                palette.background.blend(palette.control_hover).gamma_multiply(alpha),
                palette.muted.gamma_multiply(0.45 * alpha),
                palette.foreground.gamma_multiply(alpha),
            )
        } else {
            (
                palette.playback_fill.gamma_multiply(alpha),
                palette.dash.gamma_multiply(alpha),
                palette.muted.gamma_multiply(alpha),
            )
        };

        let painter = ui.painter();
        let radius = rect.height() * 0.5;
        let border_width = (theme::PLAYBACK_BORDER_WIDTH * ppp).round().max(1.0) / ppp;
        painter.rect(
            rect,
            radius,
            fill,
            Stroke::new(border_width, border),
            StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(theme::FOCUS_RING_OFFSET),
                radius + theme::FOCUS_RING_OFFSET,
                Stroke::new(theme::FOCUS_RING, palette.foreground),
                StrokeKind::Outside,
            );
        }

        let available = (rect.width() - 2.0 * pad - icon - icon_gap).max(0.0);
        let mut job = LayoutJob::simple_singleline(label.to_owned(), font, ink);
        job.wrap = TextWrapping::truncate_at_width(available);
        let galley = painter.layout_job(job);

        let total = icon + icon_gap + galley.size().x;
        let start_x = rect.center().x - total / 2.0;
        let icon_center = pos2(start_x + icon / 2.0, rect.center().y);
        if reopen.enabled {
            let lift = if reopen.animate {
                ui.ctx()
                    .animate_bool_with_time(id.with("hover"), hovered, theme::START_ARROW_SECONDS)
            } else {
                f32::from(hovered)
            };
            paint_external_icon(painter, icon_center, icon, lift * 1.5 * scale, ink, ppp);
        } else {
            let mut spinner_painter = painter.clone();
            spinner_painter.set_opacity(alpha);
            Icon::Spinner(spin).paint(&spinner_painter, icon_center, icon * 0.45, palette);
        }
        painter.galley(
            pos2(start_x + icon + icon_gap, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );

        if clickable && response.clicked() {
            Action::ReopenBrowser
        } else {
            Action::None
        }
    }
}

fn paint_external_icon(painter: &Painter, center: Pos2, side: f32, nudge: f32, color: Color32, ppp: f32) {
    let side = (side * ppp).round().max(6.0) / ppp;
    let stroke_w = (1.35 * (side / theme::WAITING_REOPEN_ICON) * ppp).round().max(1.0) / ppp;
    let stroke = Stroke::new(stroke_w, color);
    let box_rect = Rect::from_center_size(center, Vec2::splat(side)).round_to_pixels(ppp);

    // Open frame on the bottom-left, leaving the top-right corner clear for the arrow.
    let top = (box_rect.top() + side * 0.18).round_to_pixels(ppp);
    let right = (box_rect.right() - side * 0.18).round_to_pixels(ppp);
    let frame = vec![
        pos2((box_rect.left() + side * 0.46).round_to_pixels(ppp), top),
        pos2(box_rect.left(), top),
        pos2(box_rect.left(), box_rect.bottom()),
        pos2(right, box_rect.bottom()),
        pos2(right, (box_rect.top() + side * 0.54).round_to_pixels(ppp)),
    ];
    painter.add(Shape::line(frame, stroke));

    // Diagonal arrow pointing up-right, nudged softly on hover.
    let shift = vec2(nudge, -nudge);
    let tip = pos2(box_rect.right(), box_rect.top()) + shift;
    let tail = pos2(box_rect.left() + side * 0.42, box_rect.bottom() - side * 0.42) + shift;
    let barb = side * 0.36;
    painter.line_segment([tail, tip], stroke);
    painter.add(Shape::line(
        vec![pos2(tip.x - barb, tip.y), tip, pos2(tip.x, tip.y + barb)],
        stroke,
    ));
}

fn fade_text(painter: &Painter, text: TextShape, progress: f32, scale: f32) {
    // Share the glyph mesh across four faint samples, then draw only the sharp text at rest.
    let blur = progress * (1.0 - progress) * 0.75;
    if blur > 0.0 {
        let r = theme::WAITING_ROW_BLUR * scale;
        for offset in [vec2(-r, 0.0), vec2(r, 0.0), vec2(0.0, -r), vec2(0.0, r)] {
            let mut sample = text.clone();
            sample.pos += offset;
            painter.add(sample.with_opacity_factor(blur * 0.25));
        }
    }
    painter.add(text.with_opacity_factor(progress - blur));
}

// ----------------------------- MARK: Status icons

pub(super) enum Icon {
    Check(f32),
    Spinner(f32),
}

impl Icon {
    pub(super) fn paint(self, painter: &Painter, center: Pos2, radius: f32, palette: &Palette) {
        let width = (radius * 0.16).max(1.0);
        let point = |x, y| center + vec2(x, y) * radius;
        match self {
            Self::Check(draw) => {
                let ring = smooth(draw / 0.6);
                let stroke = Stroke::new(width, palette.success);
                if ring >= 1.0 {
                    painter.circle_stroke(center, radius, stroke);
                } else if ring > 0.0 {
                    let steps = (ring * 32.0).ceil() as usize;
                    let arc = (0..=steps)
                        .map(|i| {
                            let angle = (ring * i as f32 / steps as f32 - 0.25) * std::f32::consts::TAU;
                            center + egui::Vec2::angled(angle) * radius
                        })
                        .collect();
                    painter.add(Shape::line(arc, stroke));
                }
                let progress = smooth((draw - 0.6) / 0.4);
                if progress <= 0.0 {
                    return;
                }
                let start = point(-0.51, 0.0);
                let bend = point(-0.14, 0.36);
                let end = point(0.55, -0.36);
                painter.line_segment([start, start.lerp(bend, (progress * 3.0).min(1.0))], stroke);
                if progress > 1.0 / 3.0 {
                    painter.line_segment([bend, bend.lerp(end, (progress * 1.5 - 0.5).min(1.0))], stroke);
                }
            }
            Self::Spinner(angle) => {
                painter.circle_stroke(center, radius, Stroke::new(width, palette.control_pressed));
                let points = (0..=24)
                    .map(|i| center + egui::Vec2::angled(angle + i as f32 * 0.18) * radius)
                    .collect();
                painter.add(Shape::line(points, Stroke::new(width, palette.muted)));
            }
        }
    }
}
