use std::sync::LazyLock;

use app_i18n::{Language, Text};
use app_settings::ThemeChoice;
use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Align2, CursorIcon, FocusDirection, FontId, Key, Modifiers, Painter, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::onboarding::{flow::Step, layout, widgets::navigation};
use crate::theme::{self, Palette};

const OPTIONS: [(ThemeChoice, Text); 3] = [
    (ThemeChoice::System, Text::SystemTheme),
    (ThemeChoice::Dark, Text::DarkTheme),
    (ThemeChoice::Light, Text::LightTheme),
];

const INSET: f32 = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;

fn caption_height(ui: &Ui) -> f32 {
    theme::SWATCH_CAPTION_GAP + ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(theme::TEXT_SIZE)))
}

pub fn needs(ui: &Ui, palette: &Palette, language: Language) -> Vec2 {
    let width = navigation::pair_width(ui, palette, language).max(3.0 * (theme::SWATCH_MIN_WIDTH + 2.0 * INSET));
    let title = layout::title(ui, palette, language.text(Text::ChooseYourTheme), width);
    let row = theme::SWATCH_MIN_WIDTH / theme::SWATCH_ASPECT + caption_height(ui);
    vec2(
        width,
        title.size().y + theme::TITLE_GAP + row + 2.0 * INSET + navigation::HEIGHT,
    )
}

pub fn show(ui: &mut Ui, palette: &Palette, language: Language) -> (Option<Step>, Option<ThemeChoice>) {
    let column = ui.max_rect();
    let title = layout::title(ui, palette, language.text(Text::ChooseYourTheme), column.width());
    let bottom = navigation::top(column) - 2.0 * INSET;
    let header = title.size().y + theme::TITLE_GAP;
    let caption = caption_height(ui);
    let gap = (column.width() / 22.0).clamp(2.0 * INSET, theme::SWATCH_GAP);
    let width = ((column.width() - 2.0 * (gap + INSET)) / 3.0).min(theme::SWATCH_WIDTH);
    let height = (width / theme::SWATCH_ASPECT).min(bottom - column.top() - header - caption);
    let total = header + height + caption;
    let top = (column.center().y - total / 2.0).min(bottom - total).max(column.top());

    let options = OPTIONS.map(|(choice, _)| theme::preference(choice));
    let current = ui.ctx().options(|options| options.theme_preference);
    let selected = options.iter().position(|&mode| mode == current).unwrap_or_default();
    let buttons: [Response; 3] = std::array::from_fn(|i| {
        let x = column.center().x + (i as f32 - 1.0) * (width + gap);
        let rect = Rect::from_min_size(pos2(x - width / 2.0, top + header), vec2(width, height + caption));
        ui.allocate_rect(rect, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
    });
    let next = select(ui, &buttons, selected);
    for (i, button) in buttons.iter().enumerate() {
        let (choice, text) = OPTIONS[i];
        let label = language.text(text);
        let active = i == selected;
        button.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), active, label));
        if button.gained_focus() {
            button.scroll_to_me_animation(None, ScrollAnimation::none());
        }
        if ui.is_rect_visible(button.rect) {
            paint_option(ui.painter(), button, palette, height, choice, label, active);
        }
    }
    layout::show_title(ui, column, top + title.size().y, title);
    let back = navigation::back_button(ui, column, palette, language);
    let forward = navigation::continue_button(ui, column, palette, language);
    let step = if back.clicked() {
        Some(Step::Back)
    } else {
        (forward.clicked() || navigation::enter_pressed(ui, Some(buttons[selected].id))).then_some(Step::Continue)
    };
    (step, next.map(|i| OPTIONS[i].0))
}

fn select(ui: &Ui, buttons: &[Response; 3], selected: usize) -> Option<usize> {
    let focused = buttons.iter().position(Response::has_focus);
    if focused.is_some() || ui.memory(|memory| memory.focused().is_none()) {
        let direction = ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                Some(2)
            } else if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                Some(1)
            } else {
                None
            }
        });
        if let Some(direction) = direction {
            ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
            let index = (focused.unwrap_or(selected) + direction) % buttons.len();
            buttons[index].request_focus();
            return (index != selected).then_some(index);
        }
    }
    buttons.iter().position(Response::clicked).filter(|&i| i != selected)
}

// ----------------------------- MARK: Day and night

fn paint_option(
    painter: &Painter,
    button: &Response,
    palette: &Palette,
    height: f32,
    choice: ThemeChoice,
    label: &str,
    active: bool,
) {
    let rect = button.rect.with_max_y(button.rect.top() + height);
    preview(painter, rect, choice);
    let bright = active || button.hovered() || button.has_focus();
    let ink = if bright { palette.foreground } else { palette.muted };
    if active || button.hovered() {
        let stroke = if active {
            Stroke::new(theme::FOCUS_RING, ink)
        } else {
            Stroke::new(1.0, palette.muted)
        };
        painter.rect_stroke(
            rect.expand(theme::FOCUS_RING_OFFSET),
            theme::SWATCH_RADIUS + theme::FOCUS_RING_OFFSET,
            stroke,
            StrokeKind::Outside,
        );
    }
    painter.text(
        button.rect.center_bottom(),
        Align2::CENTER_BOTTOM,
        label,
        FontId::proportional(theme::TEXT_SIZE),
        ink,
    );
    if button.has_focus() {
        let mark = button.rect.center_bottom() + vec2(0.0, theme::FOCUS_RING_OFFSET);
        painter.rect_filled(
            Rect::from_center_size(mark, vec2(theme::MARK_WIDTH, theme::FOCUS_RING)),
            1.0,
            ink,
        );
    }
}

// Normalized coordinates shared by all four skies, independent of DPI and window size.
static WAVES: LazyLock<[[Vec2; 33]; 7]> = LazyLock::new(|| {
    std::array::from_fn(|row| {
        let t = row as f32 / 6.0;
        std::array::from_fn(|i| {
            let x = i as f32 / 32.0;
            let wave = (x * 7.0 + t * 2.0).sin() * 0.046 + (x * 13.0 - t * 1.5).sin() * 0.021;
            vec2(x, 0.625 + t * 0.30 + wave * (1.0 - t * 0.65))
        })
    })
});

fn preview(painter: &Painter, rect: Rect, choice: ThemeChoice) {
    let split = choice == ThemeChoice::System;
    let center = rect.center().x;
    let radius = theme::SWATCH_RADIUS.min(rect.height() * 0.13);
    for night in [false, true] {
        if !split && night != (choice == ThemeChoice::Dark) {
            continue;
        }
        let (sky, ink) = if night {
            (theme::NIGHT_SKY, theme::NIGHT_INK)
        } else {
            (theme::DAY_SKY, theme::DAY_INK)
        };
        let half = if !split {
            rect
        } else if night {
            rect.with_min_x(center)
        } else {
            rect.with_max_x(center)
        };
        let painter = painter.with_clip_rect(half);
        painter.rect_filled(rect, radius, sky);

        let unit = rect.height();
        let at = pos2(half.center().x, rect.top() + unit * 0.335);
        let r = unit * 0.115;
        painter.circle_filled(at, r, ink);
        if night {
            painter.circle_filled(at + vec2(0.44, -0.32) * r, r * 0.89, sky);
            for (x, y, size) in [
                (0.14, 0.36, 0.7),
                (0.28, 0.16, 1.0),
                (0.73, 0.47, 0.8),
                (0.85, 0.23, 1.1),
            ] {
                painter.circle_filled(half.lerp_inside(vec2(x, y)), size, ink);
            }
        } else {
            for i in 0..8 {
                let ray = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * r;
                painter.line_segment([at + ray * 1.32, at + ray * 1.7], Stroke::new(1.2, ink));
            }
        }

        // Both halves share the same horizon, so the lines meet at the system preview's seam.
        for (row, wave) in WAVES.iter().enumerate() {
            let t = row as f32 / 6.0;
            let points = wave.iter().map(|&point| rect.lerp_inside(point)).collect();
            painter.add(Shape::line(
                points,
                Stroke::new(1.0, ink.gamma_multiply(0.75 - t * 0.55)),
            ));
        }
    }
}
