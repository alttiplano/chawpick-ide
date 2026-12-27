use app_assets::font;
use app_preferences::{FontChoice, FontWeight, Typeface, Typography};
use egui::epaint::text::FontProvider;
use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, Id, TextStyle, Ui};
use std::sync::Arc;

pub fn install_system(ctx: &Context, provider: Arc<dyn FontProvider>) {
    ctx.add_font_provider(provider.clone());
    ctx.data_mut(|data| data.insert_temp(Id::unique("system_fonts"), provider));
}

pub fn system_provider(ctx: &Context) -> Option<Arc<dyn FontProvider>> {
    ctx.data(|data| data.get_temp(Id::unique("system_fonts")))
}

fn data(family: Typeface, weight: FontWeight) -> FontData {
    use FontWeight::*;
    let variable: &'static [u8] = match family {
        Typeface::Geist => font!("interface/ReefSans.ttf"),
        Typeface::Inter => font!("interface/TideSans.ttf"),
        Typeface::PlexSans => font!("interface/CoralSans.ttf"),
        Typeface::JetBrainsMono => font!("code/JetOcean.ttf"),
        Typeface::FiraCode => font!("code/FiraWave.ttf"),
        Typeface::JetBrainsMonoNl => {
            return FontData::from_static(match weight {
                Bold => font!("code/JetOceanNL-Bold.ttf"),
                SemiBold => font!("code/JetOceanNL-SemiBold.ttf"),
                _ => font!("code/JetOceanNL-Regular.ttf"),
            });
        }
        Typeface::SpaceMono => {
            return FontData::from_static(match weight {
                Bold => font!("code/SpaceAtún-Bold.ttf"),
                _ => font!("code/SpaceAtún-Regular.ttf"),
            });
        }
        Typeface::PlexMono => {
            return FontData::from_static(match weight {
                Regular => font!("code/CoralMono-Regular.ttf"),
                Medium => font!("code/CoralMono-Medium.ttf"),
                SemiBold => font!("code/CoralMono-SemiBold.ttf"),
                Bold => font!("code/CoralMono-Bold.ttf"),
            });
        }
        Typeface::Default | Typeface::Monospace => unreachable!(),
    };
    let mut data = FontData::from_static(variable);
    data.tweak.coords.push(
        b"wght",
        match weight {
            Regular => 400.,
            Medium => 500.,
            SemiBold => 600.,
            Bold => 700.,
        },
    );
    data
}

fn name(family: Typeface, weight: FontWeight) -> FontFamily {
    FontFamily::Name(format!("{family:?}-{weight:?}").into())
}

/// A preview must stay independent of the active proportional and monospace families.
pub fn preview(choice: FontChoice) -> FontId {
    FontId::new(choice.size.into(), name(choice.family, choice.weight))
}

fn bold_alias(base: &FontFamily) -> FontFamily {
    match base {
        FontFamily::Proportional => FontFamily::Name("interface-bold".into()),
        FontFamily::Monospace => FontFamily::Name("code-bold".into()),
        _ => base.clone(),
    }
}

/// Resolve the selected typeface's bold variant, including fonts without a weight axis.
pub fn bold_family(ui: &Ui, base: FontFamily) -> FontFamily {
    let bold = bold_alias(&base);
    if ui.fonts(|fonts| fonts.definitions().families.contains_key(&bold)) {
        bold
    } else {
        base
    }
}

fn definitions(choices: Typography) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    for &family in Typeface::INTERFACE.iter().chain(Typeface::CODE) {
        let fallback = if Typeface::CODE.contains(&family) {
            FontFamily::Monospace
        } else {
            FontFamily::Proportional
        };
        for &weight in family.weights() {
            let key = name(family, weight);
            let mut faces = defs.families[&fallback].clone();
            if !matches!(family, Typeface::Default | Typeface::Monospace) {
                let face = key.to_string();
                defs.font_data.insert(face.clone(), data(family, weight).into());
                faces.insert(0, face);
            }
            defs.families.insert(key, faces);
        }
    }
    for (family, choice) in [
        (FontFamily::Proportional, choices.interface),
        (FontFamily::Monospace, choices.code),
    ] {
        let bold = match choice.family {
            Typeface::Default => Typeface::Geist,
            Typeface::Monospace => Typeface::JetBrainsMono,
            family => family,
        };
        let bold_faces = defs.families[&name(bold, FontWeight::Bold)].clone();
        defs.families.insert(bold_alias(&family), bold_faces);
        let faces = defs.families[&name(choice.family, choice.weight)].clone();
        defs.families.insert(family, faces);
    }
    defs
}

pub fn same_faces(a: Typography, b: Typography) -> bool {
    let face = |font: FontChoice| (font.family, font.weight);
    face(a.interface) == face(b.interface) && face(a.code) == face(b.code)
}

/// Install the named previews and route fixed-size labels through the chosen faces.
/// Only changing a face requires a new font atlas. Slider and hover events reuse it.
pub fn install(ctx: &Context, choices: Typography) {
    let mut defs = definitions(choices);
    if ctx.os() == egui::os::OperatingSystem::Mac {
        // Some UI and code faces lack the Option glyph. Reuse the bundled Inter preview.
        let symbols = defs.families[&name(Typeface::Inter, FontWeight::Regular)][0].clone();
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let faces = defs.families.get_mut(&family).unwrap();
            if !faces.contains(&symbols) {
                faces.push(symbols.clone());
            }
        }
    }
    ctx.set_fonts(defs);
    ctx.request_repaint();
}

pub fn apply_sizes(ui: &mut Ui, choices: Typography) {
    if choices == Typography::default() {
        return;
    }
    let styles = &mut ui.style_mut().text_styles;
    if choices.interface != FontChoice::INTERFACE {
        let size = f32::from(choices.interface.size);
        styles.insert(TextStyle::Body, FontId::proportional(size));
        styles.insert(TextStyle::Button, FontId::proportional(size));
        styles.insert(TextStyle::Heading, FontId::proportional(size + 5.));
    }
    if choices.code != FontChoice::CODE {
        styles.insert(TextStyle::Monospace, FontId::monospace(choices.code.size.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_weight_has_font_data_and_keeps_the_default_fallbacks() {
        let mut choices = Typography::default();
        choices.interface.family = Typeface::Inter;
        choices.code.family = Typeface::JetBrainsMono;
        let defs = definitions(choices);
        let defaults = FontDefinitions::default();
        for &family in Typeface::INTERFACE.iter().chain(Typeface::CODE) {
            for &weight in family.weights() {
                let faces = &defs.families[&name(family, weight)];
                let base = if Typeface::CODE.contains(&family) {
                    FontFamily::Monospace
                } else {
                    FontFamily::Proportional
                };
                assert!(faces.ends_with(&defaults.families[&base]));
                if !matches!(family, Typeface::Default | Typeface::Monospace) {
                    let data = &defs.font_data[&faces[0]];
                    assert!(data.bytes().starts_with(&[0, 1, 0, 0]));
                    if family.weights().contains(&FontWeight::Medium) && family != Typeface::PlexMono {
                        assert!(
                            data.variation_axes()
                                .iter()
                                .any(|a| a.tag == "wght" && a.range.min <= 400. && a.range.max >= 700.)
                        );
                    }
                }
            }
        }
        assert_eq!(
            defs.families[&FontFamily::Proportional],
            defs.families[&preview(choices.interface).family]
        );
        assert_eq!(
            defs.families[&FontFamily::Monospace],
            defs.families[&preview(choices.code).family]
        );
        assert_eq!(
            defs.families[&bold_alias(&FontFamily::Proportional)],
            defs.families[&name(Typeface::Inter, FontWeight::Bold)]
        );
        assert_eq!(
            defs.families[&bold_alias(&FontFamily::Monospace)],
            defs.families[&name(Typeface::JetBrainsMono, FontWeight::Bold)]
        );
    }
}
