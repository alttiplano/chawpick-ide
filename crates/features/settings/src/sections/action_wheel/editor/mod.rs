use super::Target;
use app_design::components::radial;
use app_design::theme::{Accent, Palette, fonts};
use app_i18n::{Language, Text};
use app_preferences::{FontChoice, FontWeight, Panel, Typeface, Wheel, WheelAction};
use egui::{Align2, CursorIcon, FontId, Rect, Role, Sense, StrokeKind, Ui, WidgetInfo, vec2};

pub(super) const HEIGHT: f32 = 292.;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Category {
    #[default]
    Ide,
    Terminal,
    Git,
}

impl Category {
    pub(super) fn of(action: WheelAction) -> Self {
        match action {
            WheelAction::Panel(_) | WheelAction::Settings => Self::Ide,
            WheelAction::CargoRun | WheelAction::BunDev => Self::Terminal,
            WheelAction::GitCommit | WheelAction::GitPull | WheelAction::GitPush => Self::Git,
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        wheel: &Wheel,
        slot: Option<Target>,
        lang: Language,
        face: FontChoice,
    ) -> Option<Option<WheelAction>> {
        let p = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let painter = ui.painter();
        let id = ui.scope_id().with("wheel_actions");
        let current = slot.and_then(|target| target.action(wheel));
        let mut changed = None;
        let bold = label_font(ui, face);
        painter.rect(
            rect,
            17,
            p.background.lerp_to_gamma(p.foreground, 0.036),
            (1., p.muted.gamma_multiply(0.24)),
            StrokeKind::Inside,
        );
        painter.text(
            rect.left_top() + vec2(16., 29.),
            Align2::LEFT_CENTER,
            lang.text(Text::WheelActions),
            FontId::new(18., bold.family.clone()),
            p.foreground,
        );
        let label = lang.text(Text::ClearSlot);
        let clear_text = painter.layout_no_wrap(label.to_owned(), FontId::proportional(14.), p.foreground);
        let clear_rect = Rect::from_min_max(
            egui::pos2(rect.right() - 16. - clear_text.size().x - 8., rect.top() + 14.),
            egui::pos2(rect.right() - 8., rect.top() + 44.),
        );
        let clear = ui.interact(
            clear_rect,
            id.with("clear"),
            if current.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        clear.widget_info(|| WidgetInfo::labeled(Role::Button, current.is_some(), label));
        if clear.has_focus() {
            painter.rect_stroke(clear_rect, 6, (1., accent), StrokeKind::Inside);
        }
        let ink = if current.is_none() {
            p.muted
        } else if clear.has_focus() || clear.hovered() {
            p.foreground
        } else {
            accent
        };
        let clear_pos = egui::pos2(
            rect.right() - 16. - clear_text.size().x,
            clear_rect.center().y - clear_text.size().y / 2.,
        );
        painter.galley_with_override_text_color(clear_pos, clear_text, ink);
        if current.is_some() && clear.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            changed = Some(None);
        }

        self.tabs(ui, rect, lang, &bold);
        for (i, action) in WheelAction::ALL
            .into_iter()
            .filter(|&a| Self::of(a) == *self)
            .enumerate()
        {
            let row = Rect::from_min_size(
                rect.min + vec2(16., 102. + 44. * i as f32),
                vec2(rect.width() - 32., 40.),
            );
            let enabled = slot.is_some();
            if action_row(ui, row, action, current == Some(action), enabled, lang, &bold) {
                changed = Some(Some(action));
            }
        }
        if *self != Self::Ide {
            let note = painter.layout(
                lang.text(Text::WheelUnavailable).to_owned(),
                FontId::proportional(12.5),
                p.muted,
                rect.width() - 32.,
            );
            painter.galley(rect.left_bottom() + vec2(16., -13. - note.size().y), note, p.muted);
        }
        changed
    }
    fn tabs(&mut self, ui: &Ui, rect: Rect, lang: Language, bold: &FontId) {
        let id = ui.scope_id().with("wheel_categories");
        let painter = ui.painter();
        let p = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let body = FontId::proportional(14.);
        let strip = Rect::from_min_size(rect.min + vec2(16., 54.), vec2(rect.width() - 32., 40.));
        painter.rect_filled(strip, 11, p.background);
        let tabs = [
            (Self::Ide, Text::WheelIde),
            (Self::Terminal, Text::WheelTerminal),
            (Self::Git, Text::WheelGit),
        ];
        for (i, (group, key)) in tabs.into_iter().enumerate() {
            let width = (strip.width() - 8.) / 3.;
            let tab = Rect::from_min_size(strip.min + vec2(4. + width * i as f32, 4.), vec2(width, 32.));
            let response = ui.interact(tab, id.with(i), Sense::click());
            let active = group == *self;
            let label = lang.text(key);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
            if active {
                painter.rect_filled(tab, 8, ui.visuals().selection.bg_fill);
            } else if response.hovered() {
                painter.rect_filled(tab, 8, p.control_hover);
            }
            if response.has_focus() {
                painter.rect_stroke(tab, 8, (1., accent), StrokeKind::Inside);
            }
            painter.text(
                tab.center(),
                Align2::CENTER_CENTER,
                label,
                if active { bold.clone() } else { body.clone() },
                if active { p.foreground } else { p.muted },
            );
            if !active && response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *self = group;
                ui.ctx().request_repaint();
            }
        }
    }
}

fn action_row(
    ui: &Ui,
    row: Rect,
    action: WheelAction,
    active: bool,
    enabled: bool,
    lang: Language,
    bold: &FontId,
) -> bool {
    let painter = ui.painter();
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let response = ui.interact(
        row,
        ui.scope_id().with(("wheel_action", description(action) as u32)),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let label = action.label(lang);
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, active, label));
    if active || response.has_focus() || (enabled && response.hovered()) {
        painter.rect_filled(
            row,
            9,
            if active {
                p.background.lerp_to_gamma(accent, 0.16)
            } else {
                p.control_hover
            },
        );
    }
    if response.has_focus() {
        painter.rect_stroke(row, 9, (1., accent), StrokeKind::Inside);
    }
    radial::paint_action_icon(
        painter,
        row.left_center() + vec2(17., 0.),
        action,
        if active {
            accent
        } else if enabled {
            p.foreground
        } else {
            p.muted
        },
        17.,
    );
    let split = row.left() + (row.width() * 0.39).clamp(138., 158.);
    let name = painter.layout(
        label.to_owned(),
        bold.clone(),
        if enabled { p.foreground } else { p.muted },
        split - row.left() - 42.,
    );
    painter.galley(row.left_center() + vec2(34., -name.size().y / 2.), name, p.foreground);
    let detail = painter.layout(
        lang.text(description(action)).to_owned(),
        FontId::proportional(13.5),
        p.muted,
        row.right() - split - 28.,
    );
    painter.galley(
        egui::pos2(split, row.center().y - detail.size().y / 2.),
        detail,
        p.muted,
    );
    if active {
        let at = row.right_center() - vec2(15., 0.);
        painter.add(egui::Shape::line(
            vec![at + vec2(-6., 0.), at + vec2(-2., 4.), at + vec2(6., -5.)],
            (1.8, accent),
        ));
    }

    enabled && !active && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn label_font(ui: &Ui, face: FontChoice) -> FontId {
    let family = match face.family {
        Typeface::Default => Typeface::Geist,
        Typeface::Monospace => Typeface::JetBrainsMono,
        other => other,
    };
    let font = fonts::preview(FontChoice {
        family,
        weight: FontWeight::SemiBold,
        size: 14,
    });
    if ui.fonts(|fonts| fonts.definitions().families.contains_key(&font.family)) {
        font
    } else {
        FontId::proportional(14.)
    }
}

fn description(action: WheelAction) -> Text {
    match action {
        WheelAction::Panel(Panel::Left) => Text::WheelLeftHint,
        WheelAction::Panel(Panel::Right) => Text::WheelRightHint,
        WheelAction::Panel(Panel::Bottom) => Text::WheelBottomHint,
        WheelAction::Settings => Text::WheelSettingsHint,
        WheelAction::CargoRun => Text::WheelCargoHint,
        WheelAction::BunDev => Text::WheelBunHint,
        WheelAction::GitCommit => Text::WheelCommitHint,
        WheelAction::GitPull => Text::WheelPullHint,
        WheelAction::GitPush => Text::WheelPushHint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::Window;
    use egui::{Shape, Theme, pos2};

    #[test]
    fn labels_and_descriptions_fit_their_rows_in_all_languages() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        window.run(vec![], |ui| fonts::install(ui.ctx(), Default::default()));
        let wheel = Wheel::default();
        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            for &family in Typeface::INTERFACE {
                let face = FontChoice {
                    family,
                    ..FontChoice::INTERFACE
                };
                for lang in Language::ALL {
                    for width in [364., 440.] {
                        let panel = Rect::from_min_size(pos2(18., 18.), vec2(width, HEIGHT));
                        for mut group in [Category::Ide, Category::Terminal, Category::Git] {
                            let output = window.run(vec![], |ui| {
                                group.show(ui, panel, &wheel, Some(Target::Slot(0)), lang, face);
                            });
                            let labels: Vec<_> = output
                                .shapes
                                .iter()
                                .filter_map(|item| {
                                    if let Shape::Text(t) = &item.shape {
                                        Some((t.galley.text(), Rect::from_min_size(t.pos, t.galley.size())))
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            for (i, (text, rect)) in labels.iter().enumerate() {
                                assert!(
                                    panel.contains_rect(*rect),
                                    "{family:?} {lang:?} {width} {text} {rect:?}"
                                );
                                for (other, bounds) in &labels[..i] {
                                    assert!(
                                        !rect.intersects(*bounds),
                                        "{family:?} {lang:?} {width} {text} {rect:?} overlaps {other} {bounds:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
