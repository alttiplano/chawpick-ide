use crate::{Action, View};
use app_i18n::Text;
use egui::Ui;

pub(crate) fn show(ui: &mut Ui, group: Text, view: &View<'_>, confirm: &mut bool, action: &mut Option<Action>) {
    let lang = view.language;
    let Some(profile) = &view.profile else {
        ui.weak(lang.text(Text::SessionEnded));
        return;
    };
    if group == Text::Profile {
        ui.strong(profile.name);
        if ui.link(lang.text(Text::ViewProfile)).clicked() {
            *action = Some(Action::ViewProfile);
        }
        return;
    }
    ui.label(lang.text(if profile.offline {
        Text::Offline
    } else {
        Text::SessionReady
    }));
    if !profile.saved {
        ui.weak(lang.text(Text::SessionNotSaved));
    }
    ui.add_space(8.);
    if *confirm {
        ui.strong(lang.text(Text::ConfirmSignOut));
        ui.horizontal_wrapped(|ui| {
            if ui.button(lang.text(Text::Cancel)).clicked() {
                *confirm = false;
            }
            if ui.button(lang.text(Text::SignOut)).clicked() {
                *action = Some(Action::SignOut);
            }
        });
    } else if ui.button(lang.text(Text::SignOut)).clicked() {
        *confirm = true;
    }
}
