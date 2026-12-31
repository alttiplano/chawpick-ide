use super::{Threads, thread_title};
use app_i18n::{Language, Text};
use eframe::egui::{self, Button, CursorIcon, PointerButton, Ui, vec2};

pub(super) fn show(ui: &mut Ui, language: Language, threads: &mut Threads) {
    let height = (ui.text_style_height(&egui::TextStyle::Button) + 10.).max(28.);
    let new_chat = ui
        .add_sized(
            [ui.available_width(), height],
            Button::new(language.text(Text::ZenNewChat)).wrap(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if new_chat.clicked_by(PointerButton::Primary) {
        new_chat.surrender_focus();
    }
    let mut list = egui::ScrollArea::vertical().auto_shrink(false);
    if new_chat.clicked() {
        threads.create();
        list = list.vertical_scroll_offset(0.);
    }
    ui.separator();
    list.show_rows(ui, height, threads.count, |ui, rows| {
        for row in rows {
            let number = threads.count - row;
            let response = ui
                .push_id(number, |ui| {
                    ui.add(
                        Button::selectable(threads.active == number, thread_title(language, number))
                            .min_size(vec2(ui.available_width(), height))
                            .truncate(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                })
                .inner;
            if response.clicked_by(PointerButton::Primary) {
                response.surrender_focus();
            }
            if response.clicked() {
                threads.active = number;
                ui.ctx().request_repaint();
            }
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
        }
    });
}
