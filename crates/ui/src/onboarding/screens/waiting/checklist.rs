use app_i18n::{Language, Text};
use app_settings::ThemeChoice;
use eframe::egui::epaint::TextShape;
use eframe::egui::{self, Align2, FontId, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2};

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

pub(super) struct Status {
    pub(super) language: Language,
    pub(super) theme: ThemeChoice,
    pub(super) voice: &'static str,
    pub(super) progress: Progress,
    pub(super) voice_check: f32,
    pub(super) notice: bool,
}

impl Status {
    pub(super) fn draw(&self, ui: &mut Ui, palette: &Palette, m: &Metrics, elapsed: f32, spin: f32) -> bool {
        let mut retry = false;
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
            return false;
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
                    retry = ui
                        .put(button, egui::Button::new(egui::RichText::new(value).font(font.clone())))
                        .clicked();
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
        retry
    }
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
