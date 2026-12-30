mod icon;
#[cfg(test)]
mod tests;

use app_design::theme::{self, Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Color32, RichText, Stroke, Ui, vec2};
use std::path::Path;

const CONFIRM_FILL: Color32 = Color32::from_rgb(61, 214, 140);

#[derive(Clone, Copy)]
pub(super) enum Dialog<'a> {
    Save { path: &'a Path, duplicate: bool },
    Waiting,
    Replace(&'a Path),
    SaveFailed(&'a Path, Text),
    Changed(&'a Path),
    Unavailable(&'a Path),
    Recover(usize),
    RecoveryFailed,
    LocalFailed,
}

impl Dialog<'_> {
    fn message(self) -> Text {
        match self {
            Self::Save { .. } => Text::EditorPending,
            Self::Waiting => Text::EditorWaiting,
            Self::Replace(_) => Text::EditorOverwrite,
            Self::SaveFailed(_, message) => message,
            Self::Changed(_) => Text::EditorChanged,
            Self::Unavailable(_) => Text::EditorLost,
            Self::Recover(_) => Text::EditorRecovery,
            Self::RecoveryFailed => Text::EditorRecoveryFailed,
            Self::LocalFailed => Text::EditorLocalFailed,
        }
    }

    fn actions(self) -> &'static [Text] {
        use Text::*;
        match self {
            Self::Save { .. } => &[EditorDiscard, Cancel, EditorSave],
            Self::Waiting => &[Cancel],
            Self::Replace(_) => &[Cancel, EditorSaveAs, EditorReplace],
            Self::SaveFailed(_, EditorFailed) => &[EditorSaveAs, Cancel, TryAgain],
            Self::SaveFailed(..) => &[TryAgain, Cancel, EditorSaveAs],
            Self::Changed(_) => &[EditorReload, Cancel, EditorSaveAs],
            Self::Unavailable(_) => &[Cancel, EditorSaveAs],
            Self::Recover(_) => &[EditorDiscard, Cancel, EditorRecover],
            Self::RecoveryFailed | Self::LocalFailed => &[Cancel, TryAgain],
        }
    }

    pub(super) fn show(self, ctx: &egui::Context, lang: Language) -> Option<Text> {
        let palette = Palette::of(ctx);
        let frame = egui::Frame::popup(&ctx.style_of(ctx.theme()))
            .inner_margin(20)
            .corner_radius(12)
            .fill(palette.background)
            .stroke((1., palette.control_pressed));
        // A pending operation can change the actions while the dialog is open.
        let id = egui::Id::unique("editor_dialog").with((self.message(), self.actions()));
        let modal = egui::Modal::new(id).frame(frame).show(ctx, |ui| {
            let font = egui::TextStyle::Button.resolve(ui.style());
            let actions = self.actions();
            let mut row = theme::BUTTON_GAP * (actions.len() - 1) as f32;
            let buttons: Vec<_> = actions
                .iter()
                .map(|&key| {
                    let label = lang.text(key);
                    let text = ui
                        .painter()
                        .layout_no_wrap(label.into(), font.clone(), palette.foreground);
                    let width = (text.size().x.ceil() + 2. * theme::BUTTON_PADDING).max(68.);
                    row += width;
                    (key, label, width)
                })
                .collect();
            let width = if matches!(self, Self::Save { .. } | Self::Replace(_) | Self::Waiting) {
                344.
            } else {
                400.
            };
            ui.set_width((row + 1.).max(width).min((ctx.content_rect().width() - 72.).max(200.)));
            // Keep actions reachable even when the filename or path wraps across many lines.
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 180.).max(60.))
                .show(ui, |ui| self.content(ui, lang, palette));
            ui.add_space(16.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = theme::BUTTON_GAP;
                ui.add_space((ui.available_width() - row - 1.).max(0.));
                let mut choice = None;
                for (key, label, width) in buttons {
                    if action_button(ui, key, label, width, actions.last() == Some(&key), palette) {
                        choice = Some(key);
                    }
                }
                choice
            })
            .inner
        });
        modal.inner.or_else(|| modal.should_close().then_some(Text::Cancel))
    }

    fn content(self, ui: &mut Ui, lang: Language, palette: &Palette) {
        let message = self.message();
        let title = match self {
            Self::Save { path, .. } | Self::Replace(path) | Self::SaveFailed(path, _) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                lang.text_with(message, &[("name", &name)])
            }
            Self::Recover(count) => lang.text_with(message, &[("count", &count.to_string())]),
            _ => lang.text(message).to_owned(),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.;
            icon::paint(ui, self, palette);
            ui.add(egui::Label::new(RichText::new(title).heading().color(palette.foreground)).wrap());
        });
        let detail = match message {
            Text::EditorChanged => Some(Text::EditorChangedDetail),
            Text::EditorLost => Some(Text::EditorLostDetail),
            Text::EditorFailed => Some(Text::EditorFailedDetail),
            Text::EditorUnsafe => Some(Text::EditorUnsafeDetail),
            Text::EditorRecovery => Some(Text::EditorRecoveryDetail),
            Text::EditorRecoveryFailed => Some(Text::EditorRecoveryFailedDetail),
            Text::EditorLocalFailed => Some(Text::EditorLocalFailedDetail),
            _ => None,
        };
        if let Some(detail) = detail {
            ui.add(egui::Label::new(RichText::new(lang.text(detail)).color(palette.muted)).wrap());
        }
        if let Self::Save { path, duplicate: true } | Self::Changed(path) | Self::Unavailable(path) = self {
            ui.add(egui::Label::new(RichText::new(path.to_string_lossy()).color(palette.muted)).wrap());
        }
    }
}

fn action_button(ui: &mut Ui, key: Text, label: &str, width: f32, primary: bool, palette: &Palette) -> bool {
    let ink = match key {
        Text::EditorDiscard | Text::EditorReload => palette.danger,
        Text::EditorReplace => {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = palette.danger;
            widgets.hovered.weak_bg_fill = palette.danger_pressed;
            widgets.active.weak_bg_fill = palette.danger_pressed;
            palette.background
        }
        Text::Cancel => palette.foreground,
        _ if primary => {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = CONFIRM_FILL;
            widgets.hovered.weak_bg_fill = CONFIRM_FILL.lerp_to_gamma(Color32::WHITE, 0.2);
            widgets.active.weak_bg_fill = CONFIRM_FILL.lerp_to_gamma(Color32::BLACK, 0.16);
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
    }
    button.clicked()
}
