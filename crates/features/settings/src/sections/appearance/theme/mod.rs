use crate::View;
use app_design::theme::{Accent, Palette};
use app_i18n::Text;
use app_preferences::ThemeChoice;
use egui::{Align2, FontId, Rect, Role, Sense, StrokeKind, Theme, Ui, WidgetInfo, vec2};

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>) {
    let width = ((ui.available_width() - 20.) / 3.).min(160.);
    ui.horizontal(|ui| {
        for (choice, key) in [
            (ThemeChoice::System, Text::SystemTheme),
            (ThemeChoice::Light, Text::LightTheme),
            (ThemeChoice::Dark, Text::DarkTheme),
        ] {
            let label = view.language.text(key);
            let active = view.store.preferences().theme == choice;
            let (rect, response) = ui.allocate_exact_size(vec2(width, 97.), Sense::click());
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
            let preview = rect.with_max_y(rect.bottom() - 24.);
            for (theme, side) in [
                (Theme::Light, preview.with_max_x(preview.center().x)),
                (Theme::Dark, preview.with_min_x(preview.center().x)),
            ] {
                let theme = match choice {
                    ThemeChoice::System => theme,
                    ThemeChoice::Dark => Theme::Dark,
                    ThemeChoice::Light => Theme::Light,
                };
                let p = Palette::for_theme(theme);
                let painter = ui.painter().with_clip_rect(side.intersect(ui.clip_rect()));
                painter.rect_filled(preview, 7, p.background);
                let inner = preview.shrink(9.);
                let sidebar = inner.with_max_x(inner.left() + inner.width() * 0.26);
                painter.rect_filled(sidebar, 3, p.control_pressed);
                for (i, len) in [0.44, 0.60, 0.5, 0.35].into_iter().enumerate() {
                    let line = Rect::from_min_size(
                        sidebar.right_top() + vec2(7., 6. + 11. * i as f32),
                        vec2(inner.width() * len, 3.5),
                    );
                    painter.rect_filled(
                        line,
                        1,
                        if i == 0 {
                            Accent::current(ui.ctx()).color(theme)
                        } else {
                            p.muted.gamma_multiply(0.45)
                        },
                    );
                }
            }
            let p = Palette::of(ui.ctx());
            let border = if active {
                Accent::of(ui.ctx())
            } else if response.hovered() || response.has_focus() {
                p.foreground
            } else {
                p.control_pressed
            };
            ui.painter().rect_stroke(preview, 7, (2., border), StrokeKind::Inside);
            ui.painter().text(
                rect.center_bottom(),
                Align2::CENTER_BOTTOM,
                label,
                FontId::proportional(14.),
                p.foreground,
            );
            if response.clicked() {
                view.store.set_theme(choice);
            }
        }
    });
}
