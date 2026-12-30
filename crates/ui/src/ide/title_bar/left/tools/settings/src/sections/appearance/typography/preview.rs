use super::picker::family_name;
use app_design::theme::syntax::Syntax;
use app_design::theme::{Accent, Palette, fonts};
use app_i18n::{Language, Text};
use app_preferences::FontChoice;
use egui::{
    FontId, Frame, Label, RichText, Ui,
    text::{LayoutJob, TextFormat},
};

pub(super) fn show(ui: &mut Ui, lang: Language, choice: FontChoice, code: bool) {
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let syntax = Syntax::of(ui.ctx());
    let fill = if code {
        syntax.canvas
    } else {
        palette.background.lerp_to_gamma(palette.foreground, 0.035)
    };
    Frame::new()
        .fill(fill)
        .stroke((1., palette.muted.gamma_multiply(0.28)))
        .corner_radius(12)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(143.);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang.text(Text::FontSample))
                        .size(13.)
                        .color(palette.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(family_name(lang, choice.family, code))
                            .size(13.)
                            .color(accent),
                    );
                });
            });
            ui.add_space(6.);
            let font = fonts::preview(choice);
            if code {
                ui.add(Label::new(sample_code(font.clone(), syntax)).wrap());
                ui.add_space(5.);
                ui.label(
                    RichText::new("0O  1lI  =>  !=  >=  {}  []")
                        .font(font)
                        .color(palette.muted),
                );
            } else {
                ui.label(RichText::new("Aa").font(font.clone()).size(40.).color(accent));
                ui.label(
                    RichText::new(lang.text(Text::FontSentence))
                        .font(font.clone())
                        .color(palette.foreground),
                );
                ui.add_space(3.);
                ui.label(RichText::new("0123456789   !@#$%&*").font(font).color(palette.muted));
            }
        });
}

fn sample_code(font: FontId, syntax: &Syntax) -> LayoutJob {
    let gutter = syntax.line_number;
    let mut job = LayoutJob::default();
    for (text, color) in [
        ("1  ", gutter),
        ("fn ", syntax.ink("rust", "keyword").color),
        ("main", syntax.ink("rust", "function").color),
        ("() {\n", syntax.text),
        ("2  ", gutter),
        ("  let ", syntax.ink("rust", "keyword").color),
        ("sea = ", syntax.text),
        ("7", syntax.ink("rust", "number").color),
        (";\n", syntax.text),
        ("3  ", gutter),
        ("  println!", syntax.ink("rust", "function.macro").color),
        ("(\"{sea}\");\n", syntax.text),
        ("4  ", gutter),
        ("}", syntax.text),
    ] {
        job.append(text, 0., TextFormat::simple(font.clone(), color));
    }
    job
}
