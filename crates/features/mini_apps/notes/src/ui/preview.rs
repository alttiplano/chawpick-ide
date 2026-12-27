mod code_block;

use super::Editor;
use crate::model::Note;
use app_design::theme::{Accent, Palette, fonts};
use app_i18n::Language;
use egui::{Color32, FontId, Label, ScrollArea, Stroke, TextFormat, Ui, text::LayoutJob};

pub(super) fn link_color(theme: egui::Theme) -> Color32 {
    match theme {
        egui::Theme::Dark => Color32::from_rgb(114, 199, 255),
        egui::Theme::Light => Color32::from_rgb(0, 95, 173),
    }
}

impl Editor {
    pub(super) fn preview(&mut self, ui: &mut Ui, note: &mut Note, lang: Language) {
        let p = Palette::of(ui.ctx());
        let theme = ui.ctx().theme();
        let bold = fonts::bold_family(ui, egui::FontFamily::Proportional);
        let mut toggle = None;
        let mut scroll = ScrollArea::vertical()
            .id_salt(("read", &note.id))
            .auto_shrink([false, false]);
        if self.restore_preview {
            scroll = scroll.vertical_scroll_offset(note.preview_scroll);
        } else if let Some(f) = self.follow.take() {
            scroll = scroll.vertical_scroll_offset(f * self.preview_range);
        }
        let output = scroll.show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(19, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (row_index, row) in note.parsed.rows.iter().enumerate() {
                        if let Some(index) = row.block {
                            let block = &note.parsed.blocks[index];
                            let id = ui.make_persistent_id((&note.id, note.revision, index));
                            code_block::show(ui, block, id, lang, &mut self.copied_block);
                            continue;
                        }
                        if row.blank {
                            ui.add_space(egui::TextStyle::Body.resolve(ui.style()).size * 1.45);
                            continue;
                        }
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
                                let check = ui
                                    .add(egui::Checkbox::without_text(&mut value))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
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
                            let size = match row.heading {
                                1 => 28.,
                                2 => 22.,
                                3.. => 15.,
                                _ => egui::TextStyle::Body.resolve(ui.style()).size,
                            };
                            let mut links: Vec<std::ops::Range<usize>> = Vec::new();
                            let mut targets: Vec<&std::sync::Arc<str>> = Vec::new();
                            let mut offset = 0;
                            for part in &row.parts {
                                let end = offset + part.text.chars().count();
                                if let Some(url) = &part.link {
                                    if targets.last().is_some_and(|prev| std::sync::Arc::ptr_eq(prev, url))
                                        && links.last().is_some_and(|prev| prev.end == offset)
                                    {
                                        links.last_mut().unwrap().end = end;
                                    } else {
                                        links.push(offset..end);
                                        targets.push(url);
                                    }
                                }
                                offset = end;
                                let color = if part.link.is_some() {
                                    link_color(theme)
                                } else if completed {
                                    p.muted
                                } else if part.code {
                                    Accent::Orange.color(theme)
                                } else {
                                    p.foreground
                                };
                                let fmt = TextFormat {
                                    font_id: if part.code {
                                        FontId::monospace(size)
                                    } else if part.strong || row.heading != 0 {
                                        FontId::new(size, bold.clone())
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
                                job.append(&part.text, 0., fmt);
                            }
                            let label = Label::new(job).wrap();
                            if links.is_empty() {
                                ui.add(label);
                            } else {
                                let (origin, galley, _) = label.selectable(false).layout_in_ui(ui);
                                ui.painter().galley(origin, galley.clone(), p.foreground);
                                let mut rects = vec![Vec::new(); links.len()];
                                super::spans(&galley, origin, &links, |index, rect| {
                                    rects[index].push(rect);
                                });
                                let link_ink = link_color(theme);
                                for (index, segments) in rects.into_iter().enumerate() {
                                    let url = targets[index].as_ref();
                                    let mut hot = false;
                                    let mut clicked = false;
                                    for (seg, rect) in segments.iter().enumerate() {
                                        let id = ui.make_persistent_id(("link", row_index, index, seg));
                                        let response = ui.interact(*rect, id, egui::Sense::click());
                                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, url));
                                        hot |= response.hovered() || response.has_focus();
                                        clicked |= response
                                            .on_hover_text(url)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked();
                                    }
                                    if hot {
                                        for rect in &segments {
                                            ui.painter().hline(rect.x_range(), rect.bottom() - 1., (1., link_ink));
                                        }
                                    }
                                    if clicked {
                                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                    }
                                }
                            }
                        });
                        if row.heading == 1 {
                            ui.separator();
                        }
                    }
                });
        });
        note.preview_scroll = output.state.clamped_offset().y;
        self.restore_preview = false;
        self.preview_range = (output.content_size.y - output.inner_rect.height()).max(0.);
        if let Some((at, done)) = toggle {
            note.toggle_task(at, done);
            ui.ctx().request_repaint();
        }
    }
}
