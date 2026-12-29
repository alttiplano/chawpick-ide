mod checklist;

use checklist::{Action, Metrics, Reopen, Status};
use std::time::Duration;

use crate::app::SyncProgress;
use crate::onboarding::preparation::Preparation;
use app_i18n::Language;
use app_preferences::Preferences;
use eframe::egui::{self, Rect, Ui, pos2};

use super::get_started;
use crate::onboarding::palette::Palette;
use crate::onboarding::style;
use crate::onboarding::{
    Onboarding, Resume, layout,
    scene::{Logos, Scene},
};
use app_design::motion::{MotionPreference, ease_out_cubic};
use app_window::frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Workspace {
    pub controls: SyncProgress,
    pub notes: SyncProgress,
}

impl Workspace {
    pub(crate) fn local() -> Self {
        Self {
            controls: SyncProgress::Local,
            notes: SyncProgress::Local,
        }
    }

    fn failed(self) -> bool {
        [self.controls, self.notes].contains(&SyncProgress::Failed)
    }

    fn working(self) -> bool {
        [self.controls, self.notes].contains(&SyncProgress::Working)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Browser { copied: bool },
    Failed(app_voice::InstallError),
    SignedIn { voice_percent: Option<u8> },
}

impl Progress {
    fn signed_in(self) -> bool {
        !matches!(self, Self::Browser { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Stay,
    ReopenBrowser,
    RetrySync,
    Continue,
    Done,
    WithoutVoice(&'static str, app_voice::InstallError),
}

struct Timing {
    elapsed: f32,
    exit: f32,
    spin: f32,
    notice: bool,
    reopen: Option<Reopen>,
}

pub(crate) struct Waiting {
    scene: Scene,
    resume: Resume,
    started: f64,
    reopen_clicked_at: Option<f64>,
    checklist_started: Option<f64>,
    completed: Option<f64>,
    copied_until: f64,
    preparation: Preparation,
    pub(crate) workspace: Workspace,
}

impl Waiting {
    pub(crate) fn new(onboarding: Onboarding, now: f64) -> Self {
        let (mut scene, resume) = onboarding.suspend();
        scene.sound.fade_out();
        Self {
            scene,
            resume,
            started: now,
            reopen_clicked_at: None,
            checklist_started: None,
            completed: None,
            copied_until: 0.0,
            preparation: Preparation::default(),
            workspace: Workspace::local(),
        }
    }

    pub(crate) fn use_profile_voice(&mut self, language: Language, voice: Option<&str>) {
        let previous = self.resume.picker.selected.unwrap_or(language);
        let choices = super::voice::Carousel::new(voice).into_choices();
        // A transfer started before authentication belongs to the onboarding draft.
        if self.resume.voices.voice(previous).id != choices.voice(language).id {
            self.preparation = Preparation::Idle;
        }
        self.resume.picker.selected = Some(language);
        self.resume.voices = choices;
    }

    pub(crate) fn interrupt(&mut self) {
        self.preparation.interrupt();
    }

    pub(crate) fn update(
        &mut self,
        ctx: &egui::Context,
        language: Language,
        signed_in: bool,
        copied: bool,
    ) -> Progress {
        self.preparation.update(signed_in, copied, || {
            let ctx = ctx.clone();
            app_voice::VoiceInstall::start(self.resume.voices.voice(language).id, move || ctx.request_repaint())
        })
    }

    /// Continuing after another service fails must not cancel an active voice download.
    pub(crate) fn take_voice(&mut self, language: Language) -> Option<crate::app::voice::Recovery> {
        if let Preparation::Running(job) = std::mem::take(&mut self.preparation) {
            Some(crate::app::voice::Recovery::Running {
                id: self.resume.voices.voice(language).id,
                job,
                attempt: 0,
            })
        } else {
            None
        }
    }

    pub(crate) fn resume(mut self, music_paused: bool) -> Onboarding {
        if !music_paused {
            self.scene.sound.set_music_paused(false);
        }
        if let Some(artwork) = &mut self.scene.artwork {
            artwork.return_from_waiting();
        }
        self.resume.restore(self.scene)
    }

    /// Returns `Outcome::Done` without painting when the editor can take over this frame.
    /// Only an active voice transfer supplies a percentage.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        saved: &Preferences,
        motion: MotionPreference,
        progress: Progress,
    ) -> Outcome {
        let now = ui.input(|i| i.time);
        let visible = frame::is_visible(ui);
        let animate = visible && motion == MotionPreference::Normal && !saved.animation_paused;
        let Some(Timing {
            elapsed,
            exit,
            spin,
            notice,
            reopen,
        }) = self.advance(ui, progress, now, visible, animate)
        else {
            return Outcome::Done;
        };
        let signed_in = progress.signed_in();
        let language = self
            .resume
            .picker
            .selected
            .or(saved.language)
            .unwrap_or(Language::English);
        let palette = Palette::of(ui.ctx());
        let status = Status {
            language,
            theme: saved.theme,
            voice: self.resume.voices.voice(language).name,
            progress,
            workspace: self.workspace,
            notice,
            reopen,
        };
        let mut action = Action::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.base.background))
            .show(ui, |ui| {
                layout::full(
                    ui,
                    &mut self.scene.border,
                    palette,
                    language,
                    |ui, frame, column| {
                        self.scene.manta.paint_scene(ui, Some(frame), palette, true, motion);
                        if !visible {
                            return;
                        }
                        let bg_reveal = if signed_in {
                            1.0
                        } else {
                            smooth(
                                (elapsed - style::START_EXIT_WAITING_START)
                                    / (style::START_EXIT_WAITING_END - style::START_EXIT_WAITING_START),
                            )
                        };
                        let painter = ui.painter_at(frame);
                        painter.rect_filled(
                            frame,
                            0.0,
                            palette
                                .base
                                .background
                                .gamma_multiply(style::WAITING_OVERLAY_OPACITY * bg_reveal),
                        );
                        let metrics = if signed_in {
                            Metrics::checklist(column)
                        } else {
                            Metrics::browser(column)
                        };
                        if let Some(logos) = &mut self.scene.artwork {
                            status.paint_departure(ui, frame, column, logos, &metrics, elapsed);
                        }
                        action = status.draw(ui, column, palette, &metrics, elapsed, spin);
                        if exit > 0.0 {
                            let fade = exit / style::WAITING_EXIT;
                            painter.rect_filled(frame, 0.0, palette.base.background.gamma_multiply(fade * fade * fade));
                        }
                    },
                    |_, _, _| (),
                );
            });
        match action {
            Action::None => Outcome::Stay,
            Action::Continue => match progress {
                Progress::Failed(reason) => Outcome::WithoutVoice(self.resume.voices.voice(language).id, reason),
                _ => Outcome::Continue,
            },
            Action::Retry => {
                self.preparation.retry();
                ui.ctx().request_repaint();
                if self.workspace.failed() {
                    Outcome::RetrySync
                } else {
                    Outcome::Stay
                }
            }
            Action::ReopenBrowser => {
                self.reopen_clicked_at = Some(now);
                if visible {
                    ui.ctx()
                        .request_repaint_after(Duration::from_secs_f64(style::WAITING_REOPEN_COOLDOWN));
                }
                ui.ctx().request_repaint();
                Outcome::ReopenBrowser
            }
        }
    }

    /// None lets the editor draw immediately, without an extra checklist frame.
    fn advance(&mut self, ui: &Ui, progress: Progress, now: f64, visible: bool, animate: bool) -> Option<Timing> {
        if progress.signed_in() && visible {
            self.checklist_started.get_or_insert(now);
        }
        let finished = matches!(progress, Progress::SignedIn { voice_percent: None })
            && !self.workspace.working()
            && !self.workspace.failed();
        let elapsed = if animate && !finished {
            (now - self.checklist_started.unwrap_or(self.started)) as f32
        } else {
            f32::INFINITY
        };
        // Always paint the signed-in checklist. Fast responses skip straight to the
        // completed rows without waiting for any reveal animation or minimum timer.
        let exit = if finished && self.checklist_started.is_some() {
            if !animate && self.completed.is_some() {
                return None;
            }
            let age = (now - *self.completed.get_or_insert(now)) as f32;
            if age >= style::WAITING_EXIT {
                return None;
            }
            if !animate {
                ui.ctx().request_repaint();
            }
            age
        } else {
            self.completed = None;
            0.0
        };
        if matches!(progress, Progress::Browser { copied: true }) {
            self.copied_until = now + style::WAITING_COPY_SECONDS;
        }
        let notice = !progress.signed_in() && now < self.copied_until;
        if visible && notice {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(self.copied_until - now));
        }
        let reopen = if progress.signed_in() {
            None
        } else {
            let reveal_at = self.started + style::WAITING_REOPEN_DELAY;
            if now < reveal_at {
                if visible {
                    ui.ctx().request_repaint_after(Duration::from_secs_f64(reveal_at - now));
                }
                None
            } else {
                let progress = if animate {
                    ease_out_cubic(((now - reveal_at) as f32 / style::WAITING_REOPEN_FADE).clamp(0.0, 1.0))
                } else {
                    1.0
                };
                let cooldown_age = self.reopen_clicked_at.and_then(|clicked| {
                    let until = clicked + style::WAITING_REOPEN_COOLDOWN;
                    if now < until {
                        if visible {
                            ui.ctx().request_repaint_after(Duration::from_secs_f64(until - now));
                        }
                        Some((now - clicked).max(0.0) as f32)
                    } else {
                        None
                    }
                });
                Some(Reopen {
                    progress,
                    cooldown_age,
                    animate,
                })
            }
        };
        if animate {
            let intro_end = if progress.signed_in() {
                style::WAITING_REVEAL[5] + style::WAITING_ROW_FADE
            } else {
                style::START_EXIT_WAITING_END
            };
            if progress.signed_in()
                && !self.workspace.working()
                && !matches!(progress, Progress::SignedIn { voice_percent: Some(_) })
                && !finished
                && elapsed >= intro_end
            {
                return Some(Timing {
                    elapsed,
                    exit,
                    spin: 0.0,
                    notice,
                    reopen: None,
                });
            }
            let smooth_reopen = reopen.is_some_and(|r| r.progress < 1.0 || r.cooldown_age.is_some());
            let interval = if elapsed < intro_end || smooth_reopen || self.completed.is_some() {
                style::START_INTRO_INTERVAL
            } else {
                style::WAITING_SPINNER_INTERVAL
            };
            ui.ctx().request_repaint_after(Duration::from_secs_f64(interval));
        }
        let spin = if animate {
            (now % 1.0) as f32 * std::f32::consts::TAU
        } else {
            0.0
        };
        Some(Timing {
            elapsed,
            exit,
            spin,
            notice,
            reopen,
        })
    }
}

impl Status {
    fn paint_departure(&self, ui: &Ui, frame: Rect, column: Rect, logos: &mut Logos, metrics: &Metrics, elapsed: f32) {
        let signed_in = self.progress.signed_in();
        let language = self.language;
        let palette = Palette::of(ui.ctx());
        let painter = ui.painter_at(frame);
        let hero = (!signed_in && elapsed < style::START_EXIT_MARK_END)
            .then(|| get_started::Layout::compute(ui, frame, column, language, palette));

        if let Some(hero) = &hero {
            if elapsed < style::START_EXIT_LOGOS_END {
                let logo_exit = ease_out_cubic((elapsed / style::START_EXIT_LOGOS_END).clamp(0.0, 1.0));
                logos.depart(ui, frame, hero.safe_zones(), logo_exit);
            }
            if elapsed < style::START_EXIT_HEADLINE_END {
                get_started::paint_exit(ui, hero, column, language, palette, elapsed);
            }
        }
        let mark_t = if signed_in {
            1.0
        } else {
            smooth(
                (elapsed - style::START_EXIT_MARK_START) / (style::START_EXIT_MARK_END - style::START_EXIT_MARK_START),
            )
        };
        if metrics.logo {
            let target_pos = pos2(
                frame.center().x,
                metrics.top - style::WAITING_MARK_OFFSET * metrics.scale,
            );
            let target_side = style::WAITING_MARK_SIZE * metrics.scale;
            let (from_pos, from_side) = hero.as_ref().and_then(|h| h.mark).unwrap_or((target_pos, target_side));
            let pos = from_pos.lerp(target_pos, mark_t);
            let side = egui::lerp(from_side..=target_side, mark_t);
            logos.mark(&painter, pos, side, palette.base.foreground);
        } else if let Some((from_pos, from_side)) = hero.as_ref().and_then(|h| h.mark)
            && mark_t < 0.999
        {
            logos.mark(
                &painter,
                from_pos,
                from_side,
                palette.base.foreground.gamma_multiply(1.0 - mark_t),
            );
        }
    }
}

fn reveal(elapsed: f32, delay: f32) -> f32 {
    smooth((elapsed - delay) / style::WAITING_FADE)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests;
