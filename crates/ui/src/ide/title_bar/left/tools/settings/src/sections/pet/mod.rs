mod gallery;
use crate::View;
use app_i18n::Text;
use app_preferences::Companion;
use egui::Ui;

pub(crate) fn show(ui: &mut Ui, group: Text, view: &mut View<'_>) {
    let lang = view.language;
    let mut pet = view.store.preferences().pet.clone();
    match group {
        Text::Gallery => gallery::show(ui, lang, &mut pet),
        Text::Customize => {
            ui.add_enabled_ui(pet.companion != Companion::None, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut pet.name)
                        .hint_text(lang.text(Text::PetName))
                        .char_limit(24),
                );
                ui.add_space(6.);
                super::appearance::choose(ui, lang, &mut pet.color);
            });
        }
        Text::Behavior => {
            ui.add_enabled_ui(
                pet.companion != Companion::None && !view.store.preferences().reduce_motion,
                |ui| {
                    ui.checkbox(&mut pet.follow, lang.text(Text::PetReact));
                },
            );
        }
        _ => unreachable!(),
    }
    if pet != view.store.preferences().pet {
        view.store.set_pet(pet);
    }
}
