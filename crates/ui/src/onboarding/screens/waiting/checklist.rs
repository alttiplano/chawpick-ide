use app_i18n::{Language, Text};
use app_preferences::ThemeChoice;
use eframe::egui::emath::GuiRounding;
use eframe::egui::epaint::{TextShape, Vertex};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Mesh, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind,
    Theme, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::{Progress, Workspace, reveal, smooth};
use crate::app::SyncProgress;
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use app_design::theme;

pub(super) struct Metrics {
    pub(super) top: f32,
    first_row: f32,
    row_height: f32,
    center: f32,
    width: f32,
    pub(super) scale: f32,
    pub(super) logo: bool,
}

impl Metrics {
    pub(super) fn browser(column: Rect) -> Self {
        let logo = column.height() >= 228.0;
        let height = if logo { 330.0 } else { 246.0 };
        let scale = (column.width() / 530.0).min(column.height() / height).clamp(0.54, 1.0);
        let top = column.center().y - if logo { 16.0 } else { 42.0 } * scale;
        Self {
            top,
            first_row: top + (40.0 + style::WAITING_SPINNER_GAP) * scale,
            row_height: style::WAITING_ROW * scale,
            center: column.center().x,
            width: (style::WAITING_WIDTH * scale).min(column.width()),
            scale,
            logo,
        }
    }

    pub(super) fn checklist(column: Rect) -> Self {
        // Reserve the recovery row up front so failed tasks don't shift the list.
        let logo = column.height() >= 370.0;
        let compact = column.height() < 220.;
        let (height, offset, gap, row) = if compact {
            (270., 117., 32., 28.)
        } else {
            let (height, offset) = if logo { (464., 150.) } else { (400., 176.) };
            (height, offset, style::WAITING_LIST_GAP, style::WAITING_ROW)
        };
        let scale = (column.width() / 504.).min(column.height() / height).clamp(0.49, 1.);
        let top = column.center().y - offset * scale;
        Self {
            top: if logo { top - 8. * scale } else { top },
            first_row: top + (40. + gap) * scale,
            row_height: row * scale,
            center: column.center().x,
            width: (style::WAITING_WIDTH * scale).min(column.width()),
            scale,
            logo,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Reopen {
    pub(super) progress: f32,
    /// Elapsed seconds inside the post-click cooldown, if active.
    pub(super) cooldown_age: Option<f32>,
    pub(super) animate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    None,
    Retry,
    Continue,
    ReopenBrowser,
}

pub(super) struct Status {
    pub(super) language: Language,
    pub(super) theme: ThemeChoice,
    pub(super) voice: &'static str,
    pub(super) progress: Progress,
    pub(super) workspace: Workspace,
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
        let voice_percent = match self.progress {
            Progress::SignedIn { voice_percent } => voice_percent,
            _ => None,
        };
        let (title, subtitle) = match self.progress {
            Progress::Failed(error) => match crate::app::voice::message(error) {
                Text::VoiceFailed => (Text::PreparingWorkspace, Text::VoiceFailed),
                reason => (Text::VoiceFailed, reason),
            },
            Progress::Browser { .. } => (Text::WaitingForBrowser, Text::FinishInBrowser),
            _ if self.workspace.failed() => (Text::PreparingWorkspace, Text::SetupIncomplete),
            _ if self.workspace.working() || voice_percent.is_some() => {
                (Text::PreparingWorkspace, Text::EditorWillOpen)
            }
            _ => (Text::SetupReady, Text::OpeningEditor),
        };
        let scale = m.scale;
        let mut painter = ui.painter().clone();
        let header_opacity = if self.progress.signed_in() {
            reveal(elapsed, 0.0)
        } else {
            smooth((elapsed - style::START_EXIT_WAITING_START) / 0.27)
        };
        painter.set_opacity(header_opacity);
        let title_rect = painter.text(
            pos2(m.center, m.top),
            Align2::CENTER_CENTER,
            text(title),
            FontId::proportional(style::WAITING_TITLE * scale),
            palette.base.foreground,
        );
        ui.interact(title_rect, ui.scope_id().with("waiting_title"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Heading, true, text(title)));
        let subtitle = if self.notice { Text::LinkCopied } else { subtitle };
        let subtitle = self.language.text_with(subtitle, &[("app", app_brand::DISPLAY_NAME)]);
        let subtitle_rect = painter.text(
            pos2(m.center, m.top + 40.0 * scale),
            Align2::CENTER_CENTER,
            &subtitle,
            FontId::proportional(style::WAITING_TEXT * scale),
            palette.hover,
        );
        ui.interact(subtitle_rect, ui.scope_id().with("waiting_subtitle"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Label, true, subtitle.as_str()));

        if !self.progress.signed_in() {
            let label = text(Text::SessionPending);
            let font = FontId::proportional(style::WAITING_TEXT * scale);
            let galley = painter.layout_no_wrap(label.to_owned(), font, palette.base.muted);
            let radius = style::WAITING_ICON * scale / 2.0;
            let gap = 12.0 * scale;
            let width = radius * 2.0 + gap + galley.size().x;
            let rect = Rect::from_center_size(pos2(m.center, m.first_row), vec2(width, galley.size().y));
            let spinner_opacity = smooth((elapsed - (style::START_EXIT_WAITING_START + 0.10)) / 0.25);
            painter.set_opacity(spinner_opacity);
            Icon::Spinner(spin, palette.base.muted).paint(
                &painter,
                pos2(rect.left() + radius, m.first_row),
                radius,
                palette,
            );
            painter.galley(
                rect.right_top() - vec2(galley.size().x, 0.0),
                galley,
                palette.base.muted,
            );
            ui.interact(rect, ui.scope_id().with("pending_session"), Sense::hover())
                .widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
            return match self.reopen {
                Some(reopen) => self.draw_open_browser_button(ui, column, palette, m, reopen),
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
            let age = elapsed - style::WAITING_REVEAL[index] - style::WAITING_CHECK_DELAY;
            Icon::Check((age / style::WAITING_CONFIRM).clamp(0.0, 1.0))
        };
        let sync = |label, state| {
            let (value, icon) = match state {
                SyncProgress::Working => (Text::SetupSyncing, Icon::Spinner(spin, palette.base.success)),
                SyncProgress::Failed => (Text::SetupSyncFailed, Icon::Failed),
                SyncProgress::Review => (Text::SetupSyncReview, Icon::Review),
                SyncProgress::Local => (Text::SetupLocal, Icon::Review),
                SyncProgress::Ready if label == Text::Notes => (Text::SetupNotesReady, Icon::Check(1.0)),
                SyncProgress::Ready => (Text::SetupSynced, Icon::Check(1.0)),
            };
            (text(label), text(value), icon)
        };
        let voice_failed = matches!(self.progress, Progress::Failed(_));
        let rows = [
            (text(Text::SetupSession), text(Text::SessionReady), check(0)),
            (text(Text::SetupLanguage), text(Text::LanguageName), check(1)),
            (text(Text::SetupTheme), text(choice), check(2)),
            if voice_failed {
                (voice.as_str(), text(Text::VoiceFailed), Icon::Failed)
            } else {
                (
                    voice.as_str(),
                    transfer.as_deref().unwrap_or(text(Text::VoiceReady)),
                    if transfer.is_some() {
                        Icon::Spinner(spin, palette.base.success)
                    } else {
                        Icon::Check(1.0)
                    },
                )
            },
            sync(Text::SetupControls, self.workspace.controls),
            sync(Text::Notes, self.workspace.notes),
        ];
        let left = m.center - m.width / 2.0;
        let font = FontId::proportional(style::WAITING_TEXT * scale);
        for (i, (label, value, icon)) in rows.into_iter().enumerate() {
            let age = elapsed - style::WAITING_REVEAL[i];
            let progress = smooth(age / style::WAITING_ROW_FADE);
            let y = m.first_row + i as f32 * m.row_height;
            let rect = Rect::from_center_size(pos2(m.center, y), vec2(m.width, m.row_height));
            ui.interact(rect, ui.scope_id().with(("setup", i)), Sense::hover())
                .widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{label} · {value}")));
            if progress <= 0.0 {
                continue;
            }
            let mut row = ui.painter().clone();
            row.set_opacity(progress);
            let y = y + (1.0 - progress) * style::WAITING_ROW_RISE * scale;
            let radius = style::WAITING_ICON * scale / 2.0;
            icon.paint(&row, pos2(left + radius, y), radius, palette);
            for (text, anchor, x) in [
                (label, Align2::LEFT_CENTER, left + 50.0 * scale),
                (value, Align2::RIGHT_CENTER, rect.right()),
            ] {
                let galley = row.layout_no_wrap(text.to_owned(), font.clone(), palette.base.foreground);
                let origin = anchor.anchor_size(pos2(x, y), galley.size()).min;
                let shape = TextShape::new(origin, galley, palette.base.foreground);
                fade_text(ui.painter(), shape, progress, scale);
            }
        }
        if voice_failed || self.workspace.failed() {
            let y = m.first_row + 6.3 * m.row_height;
            let proceed = if voice_failed {
                Text::WithoutVoice
            } else {
                Text::Continue
            };
            for (x, width, caption, next) in [
                (left, 136., Text::TryAgain, Action::Retry),
                (left + 148. * scale, 252., proceed, Action::Continue),
            ] {
                let height = (32. * scale).max(ui.spacing().interact_size.y);
                let button = Rect::from_min_size(pos2(x, y - height * 0.5), vec2(width * scale, height));
                if ui
                    .put(
                        button,
                        egui::Button::new(egui::RichText::new(text(caption)).font(font.clone())),
                    )
                    .clicked()
                {
                    action = next;
                }
            }
        }
        action
    }

    fn draw_open_browser_button(
        &self,
        ui: &mut Ui,
        column: Rect,
        palette: &Palette,
        m: &Metrics,
        reopen: Reopen,
    ) -> Action {
        let scale = m.scale;
        let ppp = ui.pixels_per_point();
        let ring = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;
        let height = (style::WAITING_REOPEN_HEIGHT * scale).round_to_pixels(ppp);
        let font = FontId::proportional(theme::TEXT_SIZE * scale);
        let ready_text = self.language.text(Text::ReopenBrowser);
        let busy_text = self.language.text(Text::OpeningBrowser);

        let pad = style::WAITING_REOPEN_PADDING * scale;
        let icon = style::WAITING_REOPEN_ICON * scale;
        let icon_gap = style::WAITING_REOPEN_ICON_GAP * scale;
        let measure = |text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), palette.base.foreground)
                .size()
                .x
        };
        // Keep a stable width between the ready and cooldown labels so the pill never jumps.
        let open_inner = (icon + icon_gap + measure(ready_text)).max(measure(busy_text));
        let max_width = (column.width() - 2.0 * ring).max(1.0);
        let width = (open_inner + 2.0 * pad).min(max_width);

        let rise = (1.0 - reopen.progress) * style::WAITING_REOPEN_RISE * scale;
        let max_y = column.bottom() - height / 2.0 - ring;
        let min_y = m.first_row + style::WAITING_ICON * scale / 2.0 + height / 2.0 + 10.0 * scale;
        let y = (m.first_row + style::WAITING_REOPEN_GAP * scale).clamp(min_y.min(max_y), max_y) + rise;
        let rect = Rect::from_center_size(pos2(m.center, y), vec2(width, height)).round_to_pixels(ppp);

        let enabled = reopen.cooldown_age.is_none();
        let label = if enabled { ready_text } else { busy_text };
        let id = ui.scope_id().with("reopen_browser");
        let focused = ui.memory(|mem| mem.has_focus(id));
        let clickable = enabled && (reopen.progress > 0.001 || focused);
        let sense = if clickable { Sense::click() } else { Sense::hover() };
        let mut response = ui.interact(rect, id, sense);
        if clickable {
            response = response.on_hover_cursor(CursorIcon::PointingHand);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled() && enabled, label));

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
        let (fill, border, ink) = if !enabled {
            (
                palette.playback_fill.gamma_multiply(0.75 * alpha),
                palette.dash.gamma_multiply(0.85 * alpha),
                palette.faded.gamma_multiply(0.85 * alpha),
            )
        } else if pressed {
            (
                palette
                    .base
                    .background
                    .blend(palette.base.control_pressed)
                    .gamma_multiply(alpha),
                palette.base.muted.gamma_multiply(0.55 * alpha),
                palette.base.foreground.gamma_multiply(alpha),
            )
        } else if hovered || response.has_focus() {
            (
                palette
                    .base
                    .background
                    .blend(palette.base.control_hover)
                    .gamma_multiply(alpha),
                palette.base.muted.gamma_multiply(0.45 * alpha),
                palette.base.foreground.gamma_multiply(alpha),
            )
        } else {
            (
                palette.playback_fill.gamma_multiply(alpha),
                palette.dash.gamma_multiply(alpha),
                palette.base.muted.gamma_multiply(alpha),
            )
        };

        let painter = ui.painter();
        let radius = rect.height() * 0.5;
        let border_width = (style::PLAYBACK_BORDER_WIDTH * ppp).round().max(1.0) / ppp;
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
                Stroke::new(theme::FOCUS_RING, palette.base.foreground),
                StrokeKind::Outside,
            );
        }

        let dark = ui.ctx().theme() == Theme::Dark;
        let glass_center = reopen
            .cooldown_age
            .filter(|_| reopen.animate)
            .map(|age| paint_glass_sweep(painter, rect, radius, dark, age, alpha));

        if enabled {
            let available = (rect.width() - 2.0 * pad - icon - icon_gap).max(0.0);
            let mut job = LayoutJob::simple_singleline(label.to_owned(), font, ink);
            job.wrap = TextWrapping::truncate_at_width(available);
            let galley = painter.layout_job(job);

            let total = icon + icon_gap + galley.size().x;
            let start_x = rect.center().x - total / 2.0;
            let icon_center = pos2(start_x + icon / 2.0, rect.center().y);
            let lift = if reopen.animate {
                ui.ctx()
                    .animate_bool_with_time(id.with("hover"), hovered, style::START_ARROW_SECONDS)
            } else {
                f32::from(hovered)
            };
            paint_external_icon(painter, icon_center, icon, lift * 1.5 * scale, ink, ppp);
            painter.galley(
                pos2(start_x + icon + icon_gap, rect.center().y - galley.size().y / 2.0),
                galley,
                ink,
            );
        } else {
            let available = (rect.width() - 2.0 * pad).max(0.0);
            let mut job = LayoutJob::simple_singleline(label.to_owned(), font, ink);
            job.wrap = TextWrapping::truncate_at_width(available);
            let galley = painter.layout_job(job);
            let text_origin = pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            );
            painter.galley(text_origin, galley.clone(), ink);
            if let Some((cx, half_band)) = glass_center {
                paint_text_sheen(painter, text_origin, &galley, cx, half_band, palette, alpha);
            }
        }

        if clickable && response.clicked() {
            Action::ReopenBrowser
        } else {
            Action::None
        }
    }
}

/// Sweeps a soft diagonal light/glass band left-to-right clipped cleanly to the rounded pill.
/// Returns the beam center X and half-width so the label sheen stays aligned with it.
fn paint_glass_sweep(painter: &Painter, rect: Rect, radius: f32, dark: bool, age: f32, alpha: f32) -> (f32, f32) {
    let phase = (age / style::WAITING_GLASS_PERIOD).fract();
    let half_band = (rect.width() * 0.24).clamp(24.0, 48.0);
    let slant = rect.height() * 0.42;
    let cx = egui::lerp(
        (rect.left() - half_band - slant)..=(rect.right() + half_band + slant),
        phase,
    );

    let inner = rect.shrink(1.0);
    let r = (radius - 1.0).max(0.0);
    let x_min = (cx - half_band - slant).max(inner.left());
    let x_max = (cx + half_band + slant).min(inner.right());
    if x_max <= x_min + 0.5 || inner.height() <= 0.5 {
        return (cx, half_band);
    }

    const STEPS: usize = 20;
    let peak = if dark { 0.16 } else { 0.55 };
    let center_y = inner.center().y;
    let mut mesh = Mesh::default();
    mesh.vertices.reserve((STEPS + 1) * 3);
    mesh.indices.reserve(STEPS * 12);

    for step in 0..=STEPS {
        let x = egui::lerp(x_min..=x_max, step as f32 / STEPS as f32);
        let half_h = if x < inner.left() + r {
            let dx = (inner.left() + r) - x;
            (r * r - dx * dx).max(0.0).sqrt()
        } else if x > inner.right() - r {
            let dx = x - (inner.right() - r);
            (r * r - dx * dx).max(0.0).sqrt()
        } else {
            r
        };
        for y in [center_y - half_h, center_y, center_y + half_h] {
            let ny = if r > 0.0 { (y - center_y) / r } else { 0.0 };
            let u = ((x - (cx - slant * ny)) / half_band).abs();
            let intensity = if u < 1.0 {
                let c = 0.5 * (1.0 + (u * std::f32::consts::PI).cos());
                c * c
            } else {
                0.0
            };
            mesh.vertices.push(Vertex {
                pos: pos2(x, y),
                uv: egui::epaint::WHITE_UV,
                color: Color32::WHITE.gamma_multiply(intensity * peak * alpha),
            });
        }
    }
    for step in 0..STEPS {
        let a = (step * 3) as u32;
        let b = ((step + 1) * 3) as u32;
        mesh.indices
            .extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b, a + 1, a + 2, b + 1, a + 2, b + 2, b + 1]);
    }
    painter.add(Shape::mesh(mesh));
    (cx, half_band)
}

fn paint_text_sheen(
    painter: &Painter,
    origin: Pos2,
    galley: &std::sync::Arc<egui::Galley>,
    cx: f32,
    half_band: f32,
    palette: &Palette,
    alpha: f32,
) {
    let bounds = Rect::from_min_size(origin, galley.size());
    let strips = theme::PROGRESS_SHINE_ALPHA.len();
    let width = half_band * 1.4;
    let left = cx - width / 2.0;
    let strip = width / strips as f32;
    for (i, &weight) in theme::PROGRESS_SHINE_ALPHA.iter().enumerate() {
        let clip = Rect::from_min_size(
            pos2(left + i as f32 * strip, bounds.top()),
            vec2(strip, bounds.height()),
        );
        if bounds.intersects(clip) {
            painter.with_clip_rect(clip).galley_with_override_text_color(
                origin,
                galley.clone(),
                palette.base.foreground.gamma_multiply(weight * 0.5 * alpha),
            );
        }
    }
}

fn paint_external_icon(painter: &Painter, center: Pos2, side: f32, nudge: f32, color: Color32, ppp: f32) {
    let side = (side * ppp).round().max(6.0) / ppp;
    let stroke_w = (1.35 * (side / style::WAITING_REOPEN_ICON) * ppp).round().max(1.0) / ppp;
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
        let r = style::WAITING_ROW_BLUR * scale;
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
    Spinner(f32, Color32),
    Failed,
    Review,
}

impl Icon {
    pub(super) fn paint(self, painter: &Painter, center: Pos2, radius: f32, palette: &Palette) {
        let width = (radius * 0.16).max(1.0);
        let point = |x, y| center + vec2(x, y) * radius;
        match self {
            Self::Check(draw) => {
                let ring = smooth(draw / 0.6);
                let fill = smooth((draw - 0.6) / 0.4);
                if ring > 0.0 && fill < 1.0 {
                    let steps = (ring * 32.0).ceil() as usize;
                    let arc = (0..=steps)
                        .map(|i| {
                            let angle = (ring * i as f32 / steps as f32 - 0.25) * std::f32::consts::TAU;
                            center + Vec2::angled(angle) * radius
                        })
                        .collect();
                    painter.add(Shape::line(
                        arc,
                        Stroke::new(width, palette.base.success.gamma_multiply(1. - fill)),
                    ));
                }
                if fill > 0. {
                    // Include the spinner's outer stroke and round outward to a full pixel.
                    let ppp = painter.pixels_per_point();
                    let diameter = ((2. * radius + width) * ppp).ceil();
                    let rect = Rect::from_center_size(center, Vec2::splat(diameter / ppp));
                    let pixels = diameter.clamp(1., 192.) as usize;
                    let ctx = painter.ctx();
                    let id = egui::Id::unique(("onboarding_check", pixels));
                    let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
                        let texture =
                            ctx.load_texture("onboarding_check", check_mask(pixels), egui::TextureOptions::LINEAR);
                        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
                        texture
                    });
                    painter.image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        palette.base.success.gamma_multiply(fill),
                    );
                }
            }
            Self::Failed | Self::Review => {
                let color = if matches!(self, Self::Failed) {
                    palette.base.danger
                } else {
                    palette.base.info
                };
                painter.circle_stroke(center, radius, Stroke::new(width, color));
                painter.line_segment([point(0., -0.45), point(0., 0.10)], Stroke::new(width, color));
                painter.circle_filled(point(0., 0.48), width * 0.65, color);
            }
            Self::Spinner(angle, color) => {
                painter.circle_stroke(center, radius, Stroke::new(width, palette.base.control_pressed));
                let points = (0..=24)
                    .map(|i| center + egui::Vec2::angled(angle + i as f32 * 0.18) * radius)
                    .collect();
                painter.add(Shape::line(points, Stroke::new(width, color)));
            }
        }
    }
}

// Cut the tick out of the alpha mask so the animated background shows through it.
pub(super) fn check_mask(side: usize) -> egui::ColorImage {
    let radius = side as f32 / 2.;
    let mut mask = egui::ColorImage::filled([side, side], Color32::TRANSPARENT);
    for (i, pixel) in mask.pixels_mut().iter_mut().enumerate() {
        let p = vec2((i % side) as f32, (i / side) as f32) + Vec2::splat(0.5 - radius);
        let distance = |a: Vec2, b: Vec2| {
            let v = b - a;
            let u = p / radius - a;
            (u - v * (u.dot(v) / v.length_sq()).clamp(0., 1.)).length()
        };
        let bend = vec2(-0.14, 0.33);
        let tick = distance(vec2(-0.5, -0.03), bend).min(distance(bend, vec2(0.52, -0.35)));
        let edge = (radius - p.length()).min((tick - 0.14) * radius);
        *pixel = Color32::from_white_alpha(((edge + 0.5) * 255.) as u8);
    }
    mask
}
