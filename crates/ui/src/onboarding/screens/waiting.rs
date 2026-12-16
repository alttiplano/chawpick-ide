use std::time::Duration;

use app_i18n::{Language, Text};
use app_settings::{Preferences, ThemeChoice};
use eframe::egui::epaint::TextShape;
use eframe::egui::{self, Align2, FontId, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2};

use super::get_started;
use crate::components::window_frame;
use crate::onboarding::{Onboarding, layout};
use crate::theme::{self, MotionPreference, Palette};

pub struct Waiting {
    scene: Box<Onboarding>,
    started: f64,
    session_since: Option<f64>,
    voice_since: Option<f64>,
    completed: Option<f64>,
    copied_until: f64,
}

impl Waiting {
    pub fn new(mut scene: Onboarding, now: f64) -> Self {
        scene.sound.fade_out();
        Self {
            scene: Box::new(scene),
            started: now,
            session_since: None,
            voice_since: None,
            completed: None,
            copied_until: 0.0,
        }
    }

    pub fn resume(mut self, music_paused: bool) -> Onboarding {
        if !music_paused {
            self.scene.set_music_paused(false);
        }
        *self.scene
    }

    /// A percentage represents an active transfer only. A saved voice choice alone never starts one.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        saved: &Preferences,
        motion: MotionPreference,
        signed_in: bool,
        copied: bool,
        voice_percent: Option<u8>,
    ) -> bool {
        let now = ui.input(|i| i.time);
        let visible = window_frame::is_visible(ui);
        let animate = visible && motion == MotionPreference::Normal && !saved.animation_paused;
        let ready = signed_in && voice_percent.is_none();
        let elapsed = if animate && !signed_in {
            (now - self.started) as f32
        } else {
            f32::INFINITY
        };
        let exit = if ready {
            let since = self.completed.get_or_insert(now);
            if animate {
                ((now - *since) as f32 / theme::WAITING_EXIT).min(1.0)
            } else {
                1.0
            }
        } else {
            0.0
        };
        if copied {
            self.copied_until = now + 2.0;
        }
        let notice = !signed_in && now < self.copied_until;
        if notice && visible {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(self.copied_until - now));
        }
        let session_check = confirmation(&mut self.session_since, signed_in, now, animate);
        let voice_check = confirmation(&mut self.voice_since, voice_percent.is_none(), now, animate);
        // The last row shows a clock. The last check being drawn belongs to the theme.
        let intro_end = (theme::WAITING_REVEAL[3] + theme::WAITING_ROW_FADE)
            .max(theme::WAITING_REVEAL[2] + theme::WAITING_CHECK_DELAY + theme::WAITING_CHECK_DRAW);
        if animate
            && (elapsed < intro_end
                || session_check < 1.0
                || voice_check < 1.0
                || (ready && exit < 1.0)
                || voice_percent.is_some())
        {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(theme::START_INTRO_INTERVAL));
        }
        let language = self.scene.language(saved.language.unwrap_or(Language::English));
        let palette = Palette::of(ui.ctx());
        let status = Status {
            language,
            theme: saved.theme,
            voice: self.scene.carousel.voice(language).name,
            signed_in,
            voice_percent,
            session_check,
            voice_check,
            notice,
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.background))
            .show(ui, |ui| {
                layout::full(
                    ui,
                    palette,
                    language,
                    |ui, frame, column| {
                        self.scene.manta.paint_scene(ui, Some(frame), palette, true, motion);
                        if !visible {
                            return;
                        }
                        let transition = reveal(elapsed, 0.0);
                        let painter = ui.painter_at(frame);
                        painter.rect_filled(frame, 0.0, palette.background.gamma_multiply(0.55 * transition));
                        let metrics = Metrics::new(column);
                        if let Some(models) = &self.scene.artwork {
                            if transition < 1.0 {
                                models.depart(ui, frame, palette, transition);
                                let mut previous = ui.new_child(egui::UiBuilder::new().disabled());
                                previous.multiply_opacity(1.0 - transition);
                                get_started::show(
                                    &mut previous,
                                    frame,
                                    column,
                                    language,
                                    palette,
                                    false,
                                    f32::INFINITY,
                                );
                            }
                            if metrics.logo {
                                let scale = (frame.width() / 1152.0).min(frame.height() / 704.0).min(1.5);
                                let from = frame.center().y - (92.0 * scale).max(53.0);
                                let y = egui::lerp(from..=metrics.top - 49.0 * metrics.scale, transition);
                                models.mark(
                                    &painter,
                                    pos2(frame.center().x, y),
                                    48.0 * metrics.scale,
                                    palette.foreground,
                                );
                            }
                        }
                        let spin = if animate {
                            (now % 1.0) as f32 * std::f32::consts::TAU
                        } else {
                            0.0
                        };
                        status.draw(ui, palette, &metrics, elapsed, spin);
                        if animate && exit > 0.0 {
                            painter.rect_filled(frame, 0.0, palette.background.gamma_multiply(exit * exit * exit));
                        }
                    },
                    |_, _, _| (),
                );
            });
        ready && exit >= 1.0
    }
}

fn reveal(elapsed: f32, delay: f32) -> f32 {
    smooth((elapsed - delay) / theme::WAITING_FADE)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// A late confirmation draws just the icon, within the existing exit transition.
fn confirmation(since: &mut Option<f64>, done: bool, now: f64, animate: bool) -> f32 {
    if !done {
        *since = None;
        return 1.0;
    }
    let start = *since.get_or_insert(now);
    if animate {
        ((now - start) as f32 / theme::WAITING_CONFIRM).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

// ----------------------------- MARK: Checklist layout

struct Metrics {
    top: f32,
    first_row: f32,
    center: f32,
    width: f32,
    scale: f32,
    logo: bool,
}

impl Metrics {
    fn new(column: Rect) -> Self {
        let logo = column.height() >= 228.0;
        let height = if logo { 330.0 } else { 246.0 };
        let scale = (column.width() / 530.0).min(column.height() / height).clamp(0.54, 1.0);
        let gap = if logo { theme::WAITING_LIST_GAP } else { 56.0 };
        let top = column.center().y - if logo { 98.0 } else { 111.0 } * scale;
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

struct Status {
    language: Language,
    theme: ThemeChoice,
    voice: &'static str,
    signed_in: bool,
    voice_percent: Option<u8>,
    session_check: f32,
    voice_check: f32,
    notice: bool,
}

impl Status {
    fn draw(&self, ui: &Ui, palette: &Palette, m: &Metrics, elapsed: f32, spin: f32) {
        let text = |key| self.language.text(key);
        let (title, subtitle) = match (self.signed_in, self.voice_percent) {
            (false, _) => (Text::WaitingForBrowser, Text::FinishInBrowser),
            (true, Some(_)) => (Text::PreparingVoice, Text::EditorWillOpen),
            (true, None) => (Text::SetupReady, Text::OpeningEditor),
        };
        let scale = m.scale;
        let mut painter = ui.painter().clone();
        painter.set_opacity(reveal(elapsed, 0.14));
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

        let choice = match self.theme {
            ThemeChoice::System => Text::SystemTheme,
            ThemeChoice::Dark => Text::DarkTheme,
            ThemeChoice::Light => Text::LightTheme,
        };
        let session = if self.signed_in {
            Text::SessionReady
        } else {
            Text::SessionPending
        };
        let voice = self.language.text_with(Text::SetupVoice, &[("voice", self.voice)]);
        let transfer = self.voice_percent.map(|percent| {
            self.language
                .text_with(Text::VoiceDownloading, &[("percent", &percent.to_string())])
        });
        let rows = [
            (text(Text::SetupLanguage), text(Text::LanguageName), Icon::Check(1.0)),
            (
                voice.as_str(),
                transfer.as_deref().unwrap_or(text(Text::VoiceSelected)),
                if transfer.is_some() {
                    Icon::Spinner(spin)
                } else {
                    Icon::Check(self.voice_check)
                },
            ),
            (text(Text::SetupTheme), text(choice), Icon::Check(1.0)),
            (
                text(Text::SetupSession),
                text(session),
                if self.signed_in {
                    Icon::Check(self.session_check)
                } else {
                    Icon::Clock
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
            let draw = ((age - theme::WAITING_CHECK_DELAY) / theme::WAITING_CHECK_DRAW).clamp(0.0, 1.0);
            icon.paint(&row, pos2(left + radius, y), radius, palette, draw);
            for (text, anchor, x) in [
                (label, Align2::LEFT_CENTER, left + 50.0 * scale),
                (value, Align2::RIGHT_CENTER, rect.right()),
            ] {
                let galley = row.layout_no_wrap(text.to_owned(), font.clone(), palette.foreground);
                let origin = anchor.anchor_size(pos2(x, y), galley.size()).min;
                let shape = TextShape::new(origin, galley, palette.foreground);
                fade_text(ui.painter(), shape, progress, scale);
            }
        }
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

enum Icon {
    Check(f32),
    Clock,
    Spinner(f32),
}

impl Icon {
    fn paint(self, painter: &Painter, center: Pos2, radius: f32, palette: &Palette, progress: f32) {
        let width = (radius * 0.16).max(1.0);
        let point = |x, y| center + vec2(x, y) * radius;
        match self {
            Self::Check(confirmation) => {
                let draw = progress.min(confirmation);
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
            Self::Clock => {
                let stroke = Stroke::new(width, palette.muted);
                painter.circle_stroke(center, radius, stroke);
                painter.line_segment([point(0.0, -0.62), center], stroke);
                painter.line_segment([center, point(0.48, 0.0)], stroke);
            }
            Self::Spinner(angle) => {
                painter.circle_stroke(center, radius, Stroke::new(width, palette.control_pressed));
                let points = (0..=24)
                    .map(|i| center + egui::Vec2::angled(angle + i as f32 * 0.18) * radius)
                    .collect();
                painter.add(Shape::line(points, Stroke::new(width, palette.foreground)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};

    fn setup(language: Language, muted: bool) -> (Waiting, Preferences) {
        let saved = Preferences {
            language: Some(language),
            voice: Some(app_voice::voices(language)[1].id.to_owned()),
            theme: ThemeChoice::Dark,
            onboarding_step: app_settings::OnboardingStep::GetStarted,
            music_paused: muted,
            ..Preferences::default()
        };
        (Waiting::new(Onboarding::new(&saved), 0.0), saved)
    }

    #[test]
    fn rows_rise_as_they_fade_in_then_checks_finish_and_rest() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        let (mut waiting, saved) = setup(Language::Spanish, true);
        let mut frame = |time| {
            window.run_at(time, vec![], |ui| {
                waiting.show(ui, &saved, MotionPreference::Normal, false, false, None);
            })
        };
        let samples = |out: &crate::test_support::Output, label: &str| {
            out.shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text() == label => Some((t.pos.y, t.opacity_factor)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut before = frame(0.59);
        for (i, label) in ["Idioma", "Voz · Coral", "Tema", "Sesión"].iter().enumerate() {
            let start = 0.60 + 0.50 * i as f64;
            assert!(samples(&before, label).is_empty());
            let early = samples(&frame(start + 0.25), label);
            before = frame(start + 0.50);
            let late = samples(&before, label);
            assert!(early.len() > 1);
            assert_eq!(late.len(), 1);
            assert!(early.last().unwrap().0 > late[0].0);
            assert!(early.iter().all(|&(_, opacity)| opacity < late[0].1));
        }
        frame(2.7);
        assert_eq!(frame(3.0).repaint_delay, Duration::MAX);
    }

    #[test]
    fn the_circle_precedes_the_tick_and_late_confirmation_does_not_replay_it() {
        let window = Window::new(vec2(640.0, 400.0), 1.0, 1.0);
        let mut since = None;
        let mut draw = |time| {
            let out = window.run_at(time, vec![], |ui| {
                let check = confirmation(&mut since, true, time, true);
                Icon::Check(check).paint(ui.painter(), ui.max_rect().center(), 8.0, Palette::of(ui.ctx()), 1.0);
            });
            let mut counts = [0; 3];
            for shape in out.shapes {
                match shape.shape {
                    Shape::Path(_) => counts[0] += 1,
                    Shape::Circle(_) => counts[1] += 1,
                    Shape::LineSegment { .. } => counts[2] += 1,
                    _ => {}
                }
            }
            counts
        };
        assert_eq!(draw(1.0), [0, 0, 0]);
        assert_eq!(draw(1.06), [1, 0, 0]);
        assert_eq!(draw(1.12), [0, 1, 1]);
        assert_eq!(draw(1.20), [0, 1, 2]);
        assert_eq!(draw(2.0), [0, 1, 2]);
    }

    #[test]
    fn the_session_and_transfer_can_finish_in_either_order() {
        let window = Window::new(vec2(1200.0, 760.0), 1.0, 1.0);
        for session_first in [true, false] {
            let (mut waiting, saved) = setup(Language::Spanish, false);
            let mut frame = |time, signed_in, percent| {
                let mut done = false;
                let out = window.run_at(time, vec![], |ui| {
                    done = waiting.show(ui, &saved, MotionPreference::Normal, signed_in, false, percent);
                });
                (out, done)
            };
            let (first, done) = frame(1.5, false, Some(12));
            assert!(!done);
            let language = find(&first.widgets, "Idioma · Español").rect;
            let theme = find(&first.widgets, "Tema · Oscuro").rect;
            let session = find(&first.widgets, "Sesión · En espera").rect;
            let voice = find(&first.widgets, "Voz · Coral · Descargando · 12 %").rect;
            assert!(language.top() < voice.top() && voice.top() < theme.top() && theme.top() < session.top());
            let (second, done) = frame(2.0, session_first, session_first.then_some(95));
            assert!(!done);
            if session_first {
                assert_eq!(session, find(&second.widgets, "Sesión · Iniciada").rect);
                assert_eq!(voice, find(&second.widgets, "Voz · Coral · Descargando · 95 %").rect);
                assert!(second.repaint_delay < Duration::from_millis(40));
            } else {
                assert_eq!(session, find(&second.widgets, "Sesión · En espera").rect);
            }
            assert!(!frame(3.0, true, None).1);
            assert!(frame(3.5, true, None).1);
        }
    }

    #[test]
    fn the_checklist_fits_without_actions_or_idle_repaints() {
        for language in Language::ALL {
            for (size, zoom) in [
                (vec2(1200.0, 760.0), 1.0),
                (vec2(640.0, 400.0), 1.0),
                (vec2(640.0, 400.0), 2.0),
            ] {
                let window = Window::new(size, 1.0, zoom);
                for mode in [egui::Theme::Dark, egui::Theme::Light] {
                    window.set_theme(mode);
                    let (mut waiting, saved) = setup(language, true);
                    let mut frame = |time| {
                        window.run_at(time, vec![], |ui| {
                            assert!(!waiting.show(ui, &saved, MotionPreference::Reduced, false, false, None));
                        })
                    };
                    frame(0.0);
                    frame(0.5);
                    let out = frame(1.0);
                    assert_eq!(out.repaint_delay, Duration::MAX);
                    find(&out.widgets, language.text(Text::WaitingForBrowser));
                    for widget in &out.widgets {
                        assert!(window.screen().contains_rect(widget.rect), "{language:?}: {widget:?}");
                        assert_ne!(widget.text, language.text(Text::Cancel));
                        assert!(!widget.text.contains('%'));
                        if widget.role == Role::Button {
                            assert!(widget.rect.bottom() <= theme::WINDOW_BAR_HEIGHT);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cancel_restores_only_music_that_was_playing() {
        for muted in [false, true] {
            let (waiting, _) = setup(Language::Spanish, muted);
            assert!(waiting.scene.sound.music_paused);
            let scene = waiting.resume(muted);
            assert_eq!(scene.sound.music_paused, muted);
            assert_eq!(scene.flow.screen(), app_settings::OnboardingStep::GetStarted);
        }
    }
}
