use app_i18n::{Language, Text};
use app_preferences::{Controls, ControlsReview, Panel};
use eframe::egui::{self, Context, Ui};

#[derive(Debug, PartialEq)]
pub(super) enum Action {
    Wait,
    Choose(bool),
    Cancel,
}

pub(super) fn show(ctx: &Context, lang: Language, review: &ControlsReview) -> Action {
    dialog(ctx, lang, review.preview(true), review.preview(false))
}

fn dialog(ctx: &Context, lang: Language, local: &Controls, cloud: &Controls) -> Action {
    let response = egui::Modal::new(egui::Id::unique("controls_review")).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 80.).clamp(300., 650.));
        ui.heading(lang.text(Text::ReviewControls));
        ui.label(lang.text(Text::ChooseControls));
        ui.add_space(10.);
        let mut action = Action::Wait;
        egui::ScrollArea::vertical()
            .max_height(ctx.content_rect().height() * 0.48)
            .show(ui, |ui| {
                ui.columns(2, |columns| {
                    for (column, data, other, title) in [
                        (0, local, cloud, Text::UseLocalControls),
                        (1, cloud, local, Text::UseCloudControls),
                    ] {
                        let ui = &mut columns[column];
                        ui.strong(lang.text(title));
                        ui.separator();
                        summary(ui, lang, data, other);
                    }
                });
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button(lang.text(Text::UseLocalControls)).clicked() {
                action = Action::Choose(true);
            }
            if ui.button(lang.text(Text::UseCloudControls)).clicked() {
                action = Action::Choose(false);
            }
            if ui.button(lang.text(Text::Cancel)).clicked() {
                action = Action::Cancel;
            }
        });
        action
    });
    if response.should_close() {
        Action::Cancel
    } else {
        response.inner
    }
}

fn summary(ui: &mut Ui, lang: Language, data: &Controls, other: &Controls) {
    use app_preferences::Binding;
    for binding in Binding::all(data.wheels.len()) {
        let different = match binding {
            Binding::Wheel(i) => other.wheels.get(i) != Some(&data.wheels[i]),
            _ => {
                data.shortcut(binding) != other.shortcut(binding)
                    || data.is_customized(binding) != other.is_customized(binding)
            }
        };
        let name = match binding {
            Binding::ToggleMode => lang.text(Text::ToggleMode),
            Binding::Explorer(tab) => lang.text(tab.title()),
            Binding::Panel(Panel::Left) => lang.text(Text::ToggleLeft),
            Binding::Panel(Panel::Bottom) => lang.text(Text::ToggleBottom),
            Binding::Panel(Panel::Right) => lang.text(Text::ToggleRight),
            Binding::Git(action) => lang.text(action.title()),
            Binding::GitReset => lang.text(Text::GitResetShortcut),
            Binding::StartMenu => lang.text(Text::ToggleStartMenu),
            Binding::Wheel(i) => &data.wheels[i].name,
        };
        let key = data
            .shortcut(binding)
            .map_or_else(|| lang.text(Text::Unassigned).to_owned(), |k| k.to_string());
        ui.horizontal_wrapped(|ui| {
            if different {
                ui.strong(name);
            } else {
                ui.label(name);
            }
            ui.monospace(key);
        });
        if let Binding::Wheel(i) = binding {
            for (slot, action) in data.wheels[i].slots.iter().enumerate() {
                let label = action.map_or("—", |a| a.label(lang));
                let line = format!("{}   {label}", slot + 1);
                if other
                    .wheels
                    .get(i)
                    .is_some_and(|w| w.id() == data.wheels[i].id() && w.slots[slot] == *action)
                {
                    ui.weak(line);
                } else {
                    ui.strong(line);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Window, press};
    use app_window::test_support::pointer;

    #[test]
    fn review_fits_after_resize_and_accepts_only_an_explicit_selection() {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        let local = Controls::default();
        let mut cloud = local.clone();
        cloud.start_menu = None;
        for lang in Language::ALL {
            for (size, scale, theme) in [
                (crate::INITIAL_SIZE, 1., egui::Theme::Light),
                (crate::MIN_SIZE, 1.5, egui::Theme::Dark),
            ] {
                window.resize(size * scale, scale, 1.);
                window.set_theme(theme);
                let draw = |events| {
                    let mut action = Action::Wait;
                    let widgets = window.frame(events, |ui| action = dialog(ui.ctx(), lang, &local, &cloud));
                    (action, widgets)
                };
                draw(vec![]);
                draw(vec![]);
                for (text, expected) in [
                    (Text::UseLocalControls, Action::Choose(true)),
                    (Text::UseCloudControls, Action::Choose(false)),
                    (Text::Cancel, Action::Cancel),
                ] {
                    let (action, widgets) = draw(vec![]);
                    assert_eq!(action, Action::Wait);
                    let rect = widgets
                        .iter()
                        .find(|w| w.role == egui::accesskit::Role::Button && w.text == lang.text(text))
                        .unwrap()
                        .rect;
                    assert!(window.screen().contains_rect(rect));
                    draw(pointer(rect.center(), Some(true)));
                    assert_eq!(
                        draw(pointer(rect.center(), Some(false))).0,
                        expected,
                        "{lang:?} {size:?} {rect:?}"
                    );
                }
                assert_eq!(draw(press(egui::Key::Escape)).0, Action::Cancel);
            }
        }
    }
}
