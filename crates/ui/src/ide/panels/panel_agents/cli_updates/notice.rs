use super::super::code::Logos;
use super::{Control, clicked};
use crate::ide::AgentAction;
use app_agents_cli::updates::{Error, Version};
use app_design::theme::{Accent, Palette, WINDOW_BAR_HEIGHT};
use app_i18n::{Language, Text};
use app_preferences::Agent;
use eframe::egui::{self, Align2, Context, Frame, Id, Key, Order, vec2};
use std::time::Duration;

pub(super) struct Card {
    items: Vec<(Agent, Version)>,
    until: f64,
    expanded: bool,
}

impl Control {
    pub(in crate::ide::panels::panel_agents) fn notice(&mut self, ctx: &Context, lang: Language, logos: &mut Logos) {
        if self.scanning || egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let now = ctx.input(|i| i.time);
        let Some(mut card) = self.notice.take().or_else(|| {
            let items: Vec<_> = self
                .reports
                .iter()
                .filter(|(agent, r)| {
                    super::Code::LAUNCHER_AGENTS.contains(agent)
                        && r.update()
                        && !r.announced
                        && matches!(r.error, None | Some(Error::External | Error::Runtime))
                })
                .map(|(&a, r)| (a, r.latest.clone().unwrap()))
                .collect();
            (!items.is_empty()).then_some(Card {
                items,
                until: now + 10.,
                expanded: false,
            })
        }) else {
            return;
        };
        card.items.retain(|(agent, v)| {
            self.reports
                .get(agent)
                .is_some_and(|r| r.update() && r.latest.as_ref() == Some(v))
        });
        if card.items.is_empty() || (!card.expanded && now >= card.until) {
            return;
        }
        let mut dismiss = false;
        let mut sizing = false;
        let area = egui::Area::new(Id::unique("cli_update_notice"))
            .order(Order::Foreground)
            .movable(false)
            .fade_in(false)
            .anchor(Align2::RIGHT_TOP, vec2(-16., WINDOW_BAR_HEIGHT + 12.))
            .show(ctx, |ui| {
                ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
                sizing = ui.is_sizing_pass();
                Frame::popup(ui.style())
                    .inner_margin(12.)
                    .corner_radius(10.)
                    .show(ui, |ui| {
                        ui.set_width(320_f32.min(ctx.content_rect().width() - 60.));
                        let first = card.items[0].0;
                        let name = AgentAction::Known(first);
                        let title = if card.items.len() == 1 {
                            lang.text_with(Text::CliAvailable, &[("name", name.name())])
                        } else {
                            lang.text_with(Text::CliCount, &[("count", &card.items.len().to_string())])
                        };
                        ui.horizontal(|ui| {
                            let (_, rect) = ui.allocate_space(vec2(22., 22.));
                            logos.paint(ui, first, rect, true);
                            ui.add_sized(
                                vec2(ui.available_width() - 30., 24.),
                                egui::Label::new(egui::RichText::new(&title).strong())
                                    .truncate()
                                    .halign(egui::Align::Min),
                            )
                            .on_hover_text(&title);
                            let close = ui.small_button("×").on_hover_text(lang.text(Text::Close));
                            close.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, true, lang.text(Text::Close))
                            });
                            dismiss = clicked(&close);
                        });
                        if card.expanded {
                            ui.separator();
                            egui::ScrollArea::vertical()
                                .min_scrolled_height(ctx.content_rect().height() * 0.5)
                                .max_height(ctx.content_rect().height() * 0.5)
                                .show(ui, |ui| {
                                    for (agent, _) in &card.items {
                                        ui.push_id(agent, |ui| {
                                            ui.strong(AgentAction::Known(*agent).name());
                                            self.row(ui, lang, *agent);
                                        });
                                    }
                                });
                        } else {
                            let detail = if card.items.len() == 1 {
                                self.transition(first)
                            } else {
                                let mut names = card
                                    .items
                                    .iter()
                                    .take(3)
                                    .map(|(a, _)| AgentAction::Known(*a).name().to_owned())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                if card.items.len() > 3 {
                                    names.push_str(&format!(" +{}", card.items.len() - 3));
                                }
                                names
                            };
                            ui.colored_label(Palette::of(ctx).muted, detail);
                            let single = card.items.len() == 1
                                && self.reports[&first].offer.is_some()
                                && self.progress.is_none();
                            let label = if single { Text::Update } else { Text::CliReview };
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let r = ui.button(egui::RichText::new(lang.text(label)).color(Accent::of(ctx)));
                                if clicked(&r) {
                                    card.expanded = true;
                                    if single {
                                        self.confirm = self.reports[&first].offer.clone();
                                    }
                                    ctx.request_repaint();
                                }
                            });
                        }
                    });
            });
        if sizing {
            ctx.request_discard("CLI notice sizing");
        } else {
            for (a, v) in &card.items {
                self.acknowledge(*a, v);
            }
        }
        if card.expanded && (area.response.clicked_elsewhere() || ctx.input(|i| i.key_pressed(Key::Escape))) {
            dismiss = true;
        }
        if dismiss {
            self.confirm = None;
            ctx.request_repaint();
            return;
        }
        if !card.expanded {
            if area.response.contains_pointer() {
                card.until = now + 10.;
            }
            ctx.request_repaint_after(Duration::from_secs_f64((card.until - now).max(0.)));
        }
        self.notice = Some(card);
    }

    pub(super) fn acknowledge(&mut self, agent: Agent, version: &Version) {
        if let Some(report) = self.reports.get_mut(&agent)
            && !report.announced
            && report.latest.as_ref() == Some(version)
        {
            report.announced = true;
            self.shown.push((agent, version.clone()));
        }
    }

    pub(super) fn transition(&self, agent: Agent) -> String {
        let report = &self.reports[&agent];
        let format = |v: &Version| {
            if agent == Agent::Cursor {
                format!("{}.{:02}.{:02}", v.major, v.minor, v.patch)
            } else {
                format!("v{v}")
            }
        };
        match (&report.current, &report.latest) {
            (Some(a), Some(b)) => format!("{} → {}", format(a), format(b)),
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, find};
    use app_agents_cli::updates::simulated_update;
    #[test]
    fn notice_requires_confirmation_and_groups_concurrent_releases() {
        use app_window::test_support::pointer;
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut logos = Logos::default();
        let mut draw =
            |c: &mut Control, events| window.frame(events, |ui| c.notice(ui.ctx(), Language::English, &mut logos));
        for group in [false, true] {
            let mut c = Control::default();
            c.reports.insert(Agent::Codex, simulated_update());
            if group {
                let mut manual = simulated_update();
                manual.offer = None;
                manual.error = Some(Error::External);
                c.reports.insert(Agent::Kimi, manual);
            }
            let mut click = |c: &mut Control, label: &str| {
                draw(c, vec![]);
                let pos = find(&draw(c, vec![]), label).rect.center();
                assert!(window.screen().contains(pos));
                for down in [true, false] {
                    draw(c, pointer(pos, Some(down)));
                }
            };
            if group {
                click(&mut c, Language::English.text(Text::CliReview));
                assert_eq!(c.shown.len(), 2);
                assert!(c.confirm.is_none());
            }
            click(&mut c, "Update");
            assert!(c.confirm.is_some());
            assert!(c.action.is_none());
            click(&mut c, "Confirm");
            assert!(matches!(c.action,Some(super::super::CliAction::Apply(ref offer)) if offer.agent()==Agent::Codex));
            assert!(window.context().memory(|m| m.focused().is_none()));
        }
    }

    #[test]
    fn notices_wait_for_the_scan_and_announce_each_release_once() {
        let window = Window::new(crate::MIN_SIZE, 1., 1.);
        let mut c = Control::default();
        let mut logos = Logos::default();
        let mut draw =
            |c: &mut Control, time| window.run_at(time, vec![], |ui| c.notice(ui.ctx(), Language::English, &mut logos));
        for hidden in [Agent::Cursor, Agent::KiloCode, Agent::DeepSeek] {
            c.reports.insert(hidden, simulated_update());
        }
        draw(&mut c, 0.);
        assert!(c.notice.is_none() && c.shown.is_empty());
        assert_eq!(c.count(), 0);
        c.reports.insert(Agent::Codex, simulated_update());
        c.scanning = true;
        draw(&mut c, 1.);
        assert!(c.shown.is_empty());
        c.scanning = false;
        draw(&mut c, 2.);
        let output = draw(&mut c, 3.);
        find(&output.widgets, "Update available for Codex");
        find(&output.widgets, "v1.0.0 → v2.0.0");
        assert_eq!(c.shown.len(), 1);
        assert!(window.context().memory(|m| m.focused().is_none()));
        draw(&mut c, 15.);
        draw(&mut c, 16.);
        assert!(c.notice.is_none());
        assert_eq!(c.count(), 1);
        c.reports.insert(Agent::Qwen, simulated_update());
        draw(&mut c, 17.);
        draw(&mut c, 18.);
        assert_eq!(c.shown.len(), 2);
    }
}
