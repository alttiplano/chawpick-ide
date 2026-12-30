use app_design::theme::{self, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Color32, RichText, Stroke, Ui, vec2};
use std::path::Path;

const SAVE_FILL: Color32 = Color32::from_rgb(61, 214, 140);

pub(super) fn show(
    dialog: egui::Modal,
    ctx: &egui::Context,
    lang: Language,
    path: &Path,
    duplicate: bool,
) -> egui::ModalResponse<Option<Text>> {
    let palette = Palette::of(ctx);
    let icon = match ctx.theme() {
        egui::Theme::Dark => SAVE_FILL,
        egui::Theme::Light => Color32::from_rgb(22, 115, 82),
    };
    let frame = egui::Frame::popup(&ctx.style_of(ctx.theme()))
        .inner_margin(20)
        .corner_radius(12)
        .fill(palette.background)
        .stroke((1., palette.control_pressed));
    dialog.frame(frame).show(ctx, |ui| {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let actions = [Text::EditorDiscard, Text::Cancel, Text::EditorSave].map(|key| {
            let label = lang.text(key);
            let width = ui
                .painter()
                .layout_no_wrap(label.into(), font.clone(), palette.foreground)
                .size()
                .x;
            (key, label, (width.ceil() + 2. * theme::BUTTON_PADDING).max(68.))
        });
        let row = actions.iter().map(|a| a.2).sum::<f32>() + 2. * theme::BUTTON_GAP;
        ui.set_width((row + 1.).max(344.).min((ctx.content_rect().width() - 72.).max(200.)));
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let question = lang.text_with(Text::EditorPending, &[("name", &name)]);
        // Keep actions reachable when a duplicate filename needs a long path.
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 180.).max(60.))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.;
                    save_icon(ui, icon);
                    ui.add(egui::Label::new(RichText::new(question).heading().color(palette.foreground)).wrap());
                });
                if duplicate {
                    ui.add(egui::Label::new(RichText::new(path.to_string_lossy()).color(palette.muted)).wrap());
                }
            });
        ui.add_space(16.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::BUTTON_GAP;
            ui.add_space((ui.available_width() - row - 1.).max(0.));
            let mut choice = None;
            for (key, label, width) in actions {
                let ink = match key {
                    Text::EditorDiscard => palette.danger,
                    Text::EditorSave => {
                        let widgets = &mut ui.visuals_mut().widgets;
                        widgets.inactive.weak_bg_fill = SAVE_FILL;
                        widgets.hovered.weak_bg_fill = SAVE_FILL.lerp_to_gamma(Color32::WHITE, 0.2);
                        widgets.active.weak_bg_fill = SAVE_FILL.lerp_to_gamma(Color32::BLACK, 0.16);
                        Palette::for_theme(egui::Theme::Dark).background
                    }
                    _ => palette.foreground,
                };
                let button = ui
                    .add(
                        egui::Button::new(RichText::new(label).color(ink))
                            .min_size(vec2(width, theme::BUTTON_HEIGHT))
                            .stroke(Stroke::NONE)
                            .corner_radius(theme::BUTTON_RADIUS),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if button
                    .focused_via()
                    .is_some_and(|via| via != egui::FocusDirection::None)
                {
                    ui.painter().rect_stroke(
                        button.rect.expand(theme::FOCUS_RING_OFFSET),
                        theme::BUTTON_RADIUS,
                        (theme::FOCUS_RING, palette.foreground),
                        egui::StrokeKind::Inside,
                    );
                }
                if button.clicked() {
                    button.surrender_focus();
                    choice = Some(key);
                }
            }
            choice
        })
        .inner
    })
}

fn save_icon(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(36.), egui::Sense::hover());
    let painter = ui.painter();
    let at = |x, y| rect.center() + vec2(x, y);
    let stroke = Stroke::new(1.6, color);
    painter.circle_filled(rect.center(), 18., color.gamma_multiply(0.10));
    painter.add(egui::Shape::closed_line(
        vec![at(-8., -8.), at(4., -8.), at(8., -4.), at(8., 8.), at(-8., 8.)],
        stroke,
    ));
    for (edge, inner) in [(-8., -3.), (8., 2.)] {
        painter.add(egui::Shape::line(
            vec![at(-4., edge), at(-4., inner), at(4., inner), at(4., edge)],
            stroke,
        ));
    }
}

#[test]
fn save_prompt_fits_and_routes_actions_in_both_themes() {
    use crate::test_support::{Window, find, press};
    use app_window::test_support::pointer;

    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let mut window = Window::new(crate::INITIAL_SIZE, 1., 1.);
        window.set_theme(theme);
        for lang in Language::ALL {
            for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
                window.resize(size, 1., 1.);
                let duplicate = size == crate::MIN_SIZE;
                let path = Path::new("src/components/example/long_directory_name_for_the_dialog/sample.rs");
                let draw = |events| {
                    let mut choice = None;
                    let out = window.run(events, |ui| {
                        let modal = show(
                            egui::Modal::new(egui::Id::unique("test_exit")),
                            ui.ctx(),
                            lang,
                            path,
                            duplicate,
                        );
                        choice = modal.inner.or_else(|| modal.should_close().then_some(Text::Cancel));
                    });
                    (out, choice)
                };
                draw(vec![]);
                draw(vec![]);
                let out = draw(vec![]).0;
                find(
                    &out.widgets,
                    &lang.text_with(Text::EditorPending, &[("name", "sample.rs")]),
                );
                if duplicate {
                    find(&out.widgets, path.to_str().unwrap());
                }
                let mut right = 0.;
                for key in [Text::EditorDiscard, Text::Cancel, Text::EditorSave] {
                    let rect = find(&out.widgets, lang.text(key)).rect;
                    assert!(window.screen().contains_rect(rect) && rect.left() > right);
                    assert!(rect.height() >= theme::BUTTON_HEIGHT);
                    right = rect.right();
                    let pos = rect.center();
                    assert_eq!(draw(pointer(pos, None)).0.cursor, egui::CursorIcon::PointingHand);
                    draw(pointer(pos, Some(true)));
                    assert_eq!(draw(pointer(pos, Some(false))).1, Some(key));
                    assert!(window.context().memory(|m| m.focused().is_none()));
                }
                draw(press(egui::Key::Tab));
                assert!(window.context().memory(|m| m.focused().is_some()));
                assert_eq!(draw(press(egui::Key::Escape)).1, Some(Text::Cancel));
            }
        }
    }
}
