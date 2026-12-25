mod picker;
mod preview;

use crate::View;
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::{FontChoice, Typography};
use egui::{Align, Button, CursorIcon, Frame, Layout, RichText, Role, Slider, Ui, WidgetInfo, vec2};

pub(super) struct Editor {
    code: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Self { code: true }
    }
}

pub(crate) fn matches_font(lang: Language, query: &str) -> bool {
    use app_preferences::Typeface;
    Typeface::INTERFACE
        .iter()
        .chain(Typeface::CODE)
        .any(|&family| picker::family_name(lang, family, false).to_lowercase().contains(query))
}

impl Editor {
    pub(super) fn show(&mut self, ui: &mut Ui, view: &mut View<'_>) {
        let lang = view.language;
        let mut fonts = view.store.preferences().typography;
        let width = ui.available_width();
        if width >= 760. {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 22.;
                let controls_width = (width * 0.46).clamp(370., 440.);
                let sample = ui
                    .allocate_ui_with_layout(vec2(controls_width, 0.), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(controls_width);
                        self.controls(ui, lang, &mut fonts)
                    })
                    .inner;
                ui.vertical(|ui| preview::show(ui, lang, sample, self.code));
            });
        } else {
            let sample = self.controls(ui, lang, &mut fonts);
            ui.add_space(10.);
            preview::show(ui, lang, sample, self.code);
        }
        if fonts != view.store.preferences().typography {
            view.store.set_typography(fonts);
            ui.ctx().request_repaint();
        }
    }

    fn controls(&mut self, ui: &mut Ui, lang: Language, fonts: &mut Typography) -> FontChoice {
        ui.spacing_mut().item_spacing = vec2(8., 6.);
        let reset = ui
            .horizontal(|ui| {
                tabs(ui, lang, &mut self.code);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let changed = if self.code {
                        fonts.code != FontChoice::CODE
                    } else {
                        fonts.interface != FontChoice::INTERFACE
                    };
                    let button =
                        Button::new(RichText::new(lang.text(Text::FontReset)).size(13.)).frame_when_inactive(false);
                    ui.add_enabled(changed, button)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                })
                .inner
            })
            .inner;
        let (choice, default) = if self.code {
            (&mut fonts.code, FontChoice::CODE)
        } else {
            (&mut fonts.interface, FontChoice::INTERFACE)
        };
        if reset {
            *choice = default;
        }
        ui.add_space(5.);
        let hovered = picker::show(ui, lang, self.code, choice);
        ui.add_space(4.);
        size_controls(ui, lang, &mut choice.size);
        hovered.unwrap_or(*choice)
    }
}

fn tabs(ui: &mut Ui, lang: Language, code: &mut bool) {
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    Frame::new()
        .fill(palette.control_hover)
        .corner_radius(9)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                for (mode, key) in [(false, Text::FontInterface), (true, Text::FontCode)] {
                    let selected = *code == mode;
                    let label = RichText::new(lang.text(key)).size(14.).color(if selected {
                        accent
                    } else {
                        palette.foreground
                    });
                    let mut button = Button::selectable(selected, label)
                        .corner_radius(6)
                        .min_size(vec2(78., 28.));
                    if selected {
                        button = button.fill(accent.gamma_multiply(0.14));
                    }
                    if ui.add(button).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        *code = mode;
                    }
                }
            });
        });
}

fn size_controls(ui: &mut Ui, lang: Language, size: &mut u8) {
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let label = ui.label(RichText::new(lang.text(Text::FontSize)).size(13.).color(palette.muted));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        let slider_width = ui.available_width() - 2. * 30. - 3. * 8. - 54.;
        let step = |ui: &mut Ui, enabled, symbol: &str, key| {
            let button = Button::new(RichText::new(symbol).size(18.))
                .corner_radius(7)
                .min_size(vec2(30., 30.));
            let response = ui
                .add_enabled(enabled, button)
                .on_hover_cursor(CursorIcon::PointingHand);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, lang.text(key)));
            response.on_hover_text(lang.text(key)).clicked()
        };
        if step(ui, *size > *FontChoice::SIZES.start(), "−", Text::FontDecrease) {
            *size -= 1;
        }
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = slider_width.max(48.);
            ui.visuals_mut().selection.bg_fill = accent;
            ui.add(
                Slider::new(size, FontChoice::SIZES)
                    .trailing_fill(true)
                    .show_value(false),
            )
            .labelled_by(label.id)
            .on_hover_cursor(CursorIcon::PointingHand);
        });
        if step(ui, *size < *FontChoice::SIZES.end(), "+", Text::FontIncrease) {
            *size += 1;
        }
        ui.add_sized(
            [54., 30.],
            egui::Label::new(RichText::new(format!("{size} pt")).size(14.).color(accent)),
        );
    });
}
