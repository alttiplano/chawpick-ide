use app_design::theme::Accent;
use app_i18n::{Language, Text};
use app_preferences::AccentChoice;
use egui::Ui;

pub(in crate::sections) fn choose(ui: &mut Ui, lang: Language, current: &mut AccentChoice) -> bool {
    let before = *current;
    ui.horizontal_wrapped(|ui| {
        for (choice, accent, key) in [
            (AccentChoice::Blue, Accent::Blue, Text::AccentBlue),
            (AccentChoice::Orange, Accent::Orange, Text::AccentOrange),
            (AccentChoice::Green, Accent::Green, Text::AccentGreen),
        ] {
            let (dot, _) = ui.allocate_exact_size(egui::vec2(18., 26.), egui::Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 7., accent.color(ui.ctx().theme()));
            ui.selectable_value(current, choice, lang.text(key));
            ui.add_space(10.);
        }
    });
    *current != before
}
