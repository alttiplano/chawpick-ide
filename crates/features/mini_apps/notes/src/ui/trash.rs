use super::{Action, Note, child};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use egui::{Align, Button, CursorIcon, Key, Label, Layout, Modifiers, ScrollArea, Ui, vec2};

pub(crate) fn show(ui: &mut Ui, lang: Language, trash: &[(usize, Note)]) -> Option<Action> {
    let palette = Palette::of(ui.ctx());
    let bounds = ui.max_rect();
    let header = bounds.with_max_y(bounds.top() + 51.);
    ui.painter().hline(
        header.x_range(),
        header.bottom(),
        (1., palette.muted.gamma_multiply(0.25)),
    );
    let mut bar = child(
        ui,
        header.shrink2(vec2(46., 0.)),
        "trash_header",
        Layout::left_to_right(Align::Center),
    );
    bar.strong(lang.text(Text::Notes));
    bar.add(egui::Separator::default().spacing(16.).shrink(17.));
    bar.strong(lang.text(Text::NoteTrash));
    let back = bar
        .with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.button(lang.text(Text::Back))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
        })
        .inner;
    if back || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        return Some(Action::Back);
    }
    let area = bounds.with_min_y(header.bottom()).shrink2(vec2(20., 14.));
    let mut body = child(ui, area, "trash_body", Layout::top_down(Align::Min));
    if trash.is_empty() {
        body.centered_and_justified(|ui| ui.weak(lang.text(Text::NoteTrashEmpty)));
        return None;
    }
    body.label(lang.text(Text::NoteTrashInfo));
    body.add_space(10.);
    let mut action = None;
    ScrollArea::vertical().animated(false).show(&mut body, |ui| {
        for (entry, (_, note)) in trash.iter().enumerate().rev() {
            let title = note.title(lang.text(Text::NoteUntitled));
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 36.),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if ui
                        .add_sized([94., 28.], Button::new(lang.text(Text::NoteRestore)))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        action = Some(Action::Restore(entry));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(title).truncate()).on_hover_text(title);
                    });
                },
            );
            ui.separator();
        }
    });
    action
}
