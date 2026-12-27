use super::Editor;
use crate::model::Note;
use app_design::theme::{Accent, Palette};
use egui::{Color32, FontId, Label, ScrollArea, Stroke, TextFormat, Ui, text::LayoutJob};

impl Editor {
    pub(super) fn preview(&mut self, ui: &mut Ui, note: &mut Note) {
        let p = Palette::of(ui.ctx());
        let mut toggle = None;
        let mut scroll = ScrollArea::vertical()
            .id_salt(("read", &note.id))
            .auto_shrink([false, false]);
        if let Some(f) = self.follow.take() {
            scroll = scroll.vertical_scroll_offset(f * self.preview_range);
        }
        let output = scroll.show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(19, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for row in &note.parsed.rows {
                        if row.gap {
                            ui.separator();
                            continue;
                        }
                        if row.heading != 0 {
                            ui.add_space(if row.heading == 1 { 3. } else { 13. });
                        }
                        ui.horizontal_top(|ui| {
                            if let Some((at, done)) = row.marker {
                                let mut value = done;
                                let check = ui.add(egui::Checkbox::without_text(&mut value));
                                check.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::Role::CheckBox,
                                        true,
                                        done,
                                        row.parts.first().map_or("", |p| p.text.as_str()),
                                    )
                                });
                                if check.clicked() {
                                    toggle = Some((at, done));
                                }
                            } else if let Some(bullet) = &row.bullet {
                                ui.label(bullet);
                            }
                            let mut job = LayoutJob::default();
                            let completed = row.marker.is_some_and(|(_, done)| done);
                            for part in &row.parts {
                                let size = match row.heading {
                                    1 => 22.,
                                    2 => 17.,
                                    3.. => 15.,
                                    _ => egui::TextStyle::Body.resolve(ui.style()).size,
                                };
                                let color = if completed {
                                    p.muted
                                } else if part.code {
                                    Accent::Orange.color(ui.ctx().theme())
                                } else {
                                    p.foreground
                                };
                                let mut fmt = TextFormat {
                                    font_id: if part.code {
                                        FontId::monospace(size)
                                    } else {
                                        FontId::proportional(size)
                                    },
                                    color,
                                    italics: part.italic,
                                    background: if part.code {
                                        p.control_hover
                                    } else {
                                        Color32::TRANSPARENT
                                    },
                                    strikethrough: if completed {
                                        Stroke::new(1., p.muted)
                                    } else {
                                        Stroke::NONE
                                    },
                                    line_height: Some(size * 1.45),
                                    ..Default::default()
                                };
                                if part.strong || row.heading != 0 {
                                    fmt.coords.push(b"wght", 700.);
                                }
                                job.append(&part.text, 0., fmt);
                            }
                            ui.add(Label::new(job).wrap());
                        });
                        if row.heading == 1 {
                            ui.separator();
                        }
                    }
                });
        });
        self.preview_range = (output.content_size.y - output.inner_rect.height()).max(0.);
        if let Some((at, done)) = toggle {
            super::toggle(note, at, done);
            ui.ctx().request_repaint();
        }
    }
}
