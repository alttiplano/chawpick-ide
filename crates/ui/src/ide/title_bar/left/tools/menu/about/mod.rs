mod artwork;
mod style;

use app_design::{
    motion::MotionPreference,
    theme::{Accent, Palette},
};
use app_i18n::{Language, Text};
use eframe::egui::{self, Align, Button, Context, Layout, RichText, Ui, ViewportId, vec2};

#[derive(Default)]
pub(super) struct About {
    artwork: artwork::Artwork,
    expanded: bool,
    copied: bool,
}

pub(super) fn title(language: Language) -> String {
    language.text_with(Text::AboutApp, &[("app", app_brand::DISPLAY_NAME)])
}

fn version(language: Language) -> String {
    language.text_with(Text::AboutVersion, &[("version", app_brand::VERSION)])
}

fn details() -> [(Text, &'static str); 2] {
    [
        (Text::AboutSystem, std::env::consts::OS),
        (Text::AboutArchitecture, std::env::consts::ARCH),
    ]
}

fn report(language: Language) -> String {
    let mut lines = vec![app_brand::DISPLAY_NAME.to_owned(), version(language)];
    for (label, value) in details() {
        lines.push(format!("{}: {value}", language.text(label)));
    }
    lines.join("\n")
}

impl About {
    pub(super) fn show(&mut self, ctx: &Context, language: Language, motion: MotionPreference, focus: bool) -> bool {
        app_window::show_dialog(
            ctx,
            ViewportId::from_hash_of("about_chawpick"),
            &title(language),
            style::SIZE,
            focus,
            |ui| self.content(ui, language, motion),
        )
    }

    fn content(&mut self, ui: &mut Ui, language: Language, motion: MotionPreference) -> bool {
        let palette = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        ui.visuals_mut().override_text_color = Some(palette.foreground);
        ui.spacing_mut().item_spacing.y = 4.;
        let bounds = ui.max_rect();
        ui.add_space(24.);
        self.artwork.show(ui, motion);
        ui.painter().rect_stroke(
            bounds,
            0.,
            (1., palette.muted.gamma_multiply(0.29)),
            egui::StrokeKind::Inside,
        );
        let dismiss = close_button(ui, language, bounds);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(app_brand::DISPLAY_NAME).strong().size(21.));
            ui.colored_label(palette.muted, version(language));
            ui.add_space(6.);
            let label = language.text(Text::TechnicalDetails);
            let toggle = ui
                .add(Button::new(RichText::new(label).color(accent)).frame(false))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if toggle.clicked() {
                self.expanded = !self.expanded;
            }
            let center = toggle.rect.right_center() + vec2(7., 0.);
            let dy = if self.expanded { 2. } else { -2. };
            ui.painter().add(egui::Shape::line(
                vec![center + vec2(-4., dy), center - vec2(0., dy), center + vec2(4., dy)],
                (1.25, accent),
            ));
        });
        if self.expanded {
            for (key, value) in details() {
                ui.horizontal(|ui| {
                    ui.add_space(20.);
                    ui.colored_label(palette.muted, language.text(key));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(20.);
                        ui.monospace(value);
                    });
                });
            }
        }
        ui.add_space((ui.available_height() - style::FOOTER).max(0.));
        let close = ui
            .with_layout(Layout::right_to_left(Align::Center), |ui| {
                let size = vec2(80., 28.);
                ui.add_space(14.);
                let ok = ui
                    .scope(|ui| {
                        let widgets = &mut ui.visuals_mut().widgets;
                        widgets.inactive.weak_bg_fill = accent;
                        widgets.hovered.weak_bg_fill = accent.lerp_to_gamma(palette.foreground, 0.10);
                        widgets.active.weak_bg_fill = accent;
                        ui.add_sized(
                            size,
                            Button::new(RichText::new(language.text(Text::AboutOk)).color(palette.background))
                                .stroke(egui::Stroke::NONE),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                    })
                    .inner;
                let key = if self.copied {
                    Text::DetailsCopied
                } else {
                    Text::CopyDetails
                };
                if ui
                    .add_sized(size, Button::new(language.text(key)).stroke(egui::Stroke::NONE))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.ctx().copy_text(report(language));
                    self.copied = true;
                }
                ok.clicked()
            })
            .inner;
        dismiss || close || super::key(ui, egui::Key::Escape)
    }
}

fn close_button(ui: &Ui, language: Language, bounds: egui::Rect) -> bool {
    let center = bounds.right_top() + vec2(-18., 18.);
    let rect = egui::Rect::from_center_size(center, vec2(28., 28.));
    let response = ui
        .interact(rect, ui.scope_id().with("about_close"), egui::Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, language.text(Text::Close)));
    super::style::highlight(ui, &response);
    let palette = Palette::of(ui.ctx());
    let color = if response.hovered() || response.has_focus() {
        palette.foreground
    } else {
        palette.muted
    };
    for offset in [vec2(4., 4.), vec2(4., -4.)] {
        ui.painter()
            .line_segment([center - offset, center + offset], (1.5, color));
    }
    response.clicked()
}
