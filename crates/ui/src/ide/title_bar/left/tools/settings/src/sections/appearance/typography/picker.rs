use app_design::theme::{Accent, Palette, fonts};
use app_i18n::{Language, Text};
use app_preferences::{FontChoice, FontWeight, Typeface};
use egui::{Align, Button, ComboBox, CursorIcon, Layout, RichText, Shape, Ui, vec2};

pub(super) fn family_name(lang: Language, family: Typeface, code: bool) -> &'static str {
    match family {
        Typeface::Monospace if !code => lang.text(Text::FontMono),
        Typeface::Default | Typeface::Monospace => lang.text(Text::FontDefault),
        Typeface::Geist => "Reef Sans",
        Typeface::Inter => "Tide Sans",
        Typeface::PlexSans => "Coral Sans",
        Typeface::JetBrainsMono => "JetOcean",
        Typeface::JetBrainsMonoNl => "JetOcean NL",
        Typeface::SpaceMono => "Space Atún",
        Typeface::FiraCode => "Fira Wave",
        Typeface::PlexMono => "Coral Mono",
    }
}

fn weight_name(lang: Language, weight: FontWeight) -> &'static str {
    lang.text(match weight {
        FontWeight::Regular => Text::FontRegular,
        FontWeight::Medium => Text::FontMedium,
        FontWeight::SemiBold => Text::FontSemiBold,
        FontWeight::Bold => Text::FontBold,
    })
}

pub(super) fn show(ui: &mut Ui, lang: Language, code: bool, choice: &mut FontChoice) -> Option<FontChoice> {
    let families = if code { Typeface::CODE } else { Typeface::INTERFACE };
    let mut preview = None;
    let gap = 12.;
    let weight_width = (ui.available_width() * 0.38).clamp(136., 190.);
    let family_width = ui.available_width() - gap - weight_width;
    let layout = Layout::top_down(Align::Min);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(vec2(family_width, 0.), layout, |ui| {
            let name = |item: FontChoice| family_name(lang, item.family, code);
            let options = families.iter().map(|&family| choice.with_family(family));
            let selected = field(ui, (Text::FontFamily, lang), *choice, options, name, &mut preview);
            if let Some(font) = selected {
                *choice = font;
            }
        });
        ui.allocate_ui_with_layout(vec2(weight_width, 0.), layout, |ui| {
            let weights = choice.family.weights();
            let name = |item: FontChoice| {
                if weights.len() == 1 {
                    lang.text(Text::FontDefault)
                } else {
                    weight_name(lang, item.weight)
                }
            };
            let current = *choice;
            let options = weights.iter().map(|&weight| FontChoice { weight, ..current });
            ui.add_enabled_ui(weights.len() > 1, |ui| {
                if let Some(font) = field(ui, (Text::FontWeight, lang), *choice, options, name, &mut preview) {
                    *choice = font;
                }
            });
        });
    });
    preview
}

fn field(
    ui: &mut Ui,
    (key, lang): (Text, Language),
    current: FontChoice,
    options: impl Iterator<Item = FontChoice>,
    name: impl Fn(FontChoice) -> &'static str,
    preview: &mut Option<FontChoice>,
) -> Option<FontChoice> {
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let label = ui.label(RichText::new(lang.text(key)).size(13.).color(palette.muted));
    ui.spacing_mut().interact_size.y = 36.;
    ui.spacing_mut().button_padding.x = 10.;
    ui.spacing_mut().item_spacing.x = 6.;
    ui.visuals_mut().widgets.inactive.corner_radius = 7.into();
    ui.visuals_mut().widgets.inactive.weak_bg_fill = palette.control_hover;
    let caption = |font| {
        RichText::new(name(font))
            .font(fonts::preview(font))
            .size(14.)
            .color(palette.foreground)
    };
    let mut selected = None;
    let id = egui::IdSalt::new(key as u32);
    let was_open = ComboBox::is_open(ui.ctx(), ui.make_persistent_id(id));
    let result = ComboBox::from_id_salt(key as u32)
        .selected_text(caption(current))
        .width(ui.available_width())
        .truncate()
        .icon(move |ui, rect, _, open| {
            let c = rect.center();
            let dy = if open { -2. } else { 2. };
            ui.painter().add(Shape::line(
                vec![c + vec2(-4., -dy), c + vec2(0., dy), c + vec2(4., -dy)],
                (1.5, if open { accent } else { palette.muted }),
            ));
        })
        .show_ui(ui, |ui| {
            ui.visuals_mut().selection.bg_fill = palette.background.lerp_to_gamma(accent, 0.22);
            ui.spacing_mut().item_spacing.y = 2.;
            ui.spacing_mut().interact_size.y = 30.;
            for font in options {
                let row = ui
                    .add_sized(
                        [ui.available_width(), 30.],
                        Button::selectable(font == current, caption(font)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if !was_open && font == current {
                    row.request_focus();
                }
                if row.hovered() || (row.has_focus() && preview.is_none()) {
                    *preview = Some(font);
                }
                if row.clicked() {
                    selected = Some(font);
                    ui.close();
                }
            }
        });
    let response = result
        .response
        .labelled_by(label.id)
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.has_focus() || result.inner.is_some() {
        ui.painter()
            .rect_stroke(response.rect, 7, (1., accent), egui::StrokeKind::Inside);
    }
    selected
}
