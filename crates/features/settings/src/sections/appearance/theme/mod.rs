mod preview;

use crate::View;
use app_design::theme::{self, Accent, Palette};
use app_i18n::Text;
use app_preferences::ThemeChoice;
use egui::{
    Align2, CursorIcon, FocusDirection, FontId, Key, Modifiers, Rect, Response, Role, Sense, StrokeKind, Ui,
    WidgetInfo, vec2,
};

const OPTIONS: [(ThemeChoice, Text); 3] = [
    (ThemeChoice::System, Text::SystemTheme),
    (ThemeChoice::Light, Text::LightTheme),
    (ThemeChoice::Dark, Text::DarkTheme),
];

pub(super) fn show(ui: &mut Ui, view: &mut View<'_>) {
    let inset = theme::FOCUS_RING_OFFSET + theme::FOCUS_RING;
    let gap = (ui.available_width() / 22.).clamp(2. * inset, 20.);
    let width = ((ui.available_width() - 2. * (gap + inset)) / 3.).clamp(1., 163.4);
    let height = width.min(preview::SWATCH_WIDTH) / preview::SWATCH_ASPECT;
    let font = FontId::proportional(theme::TEXT_SIZE);
    let caption = 14. + ui.fonts_mut(|fonts| fonts.row_height(&font));
    let size = vec2(width, height + caption);
    let (_, row) = ui.allocate_space(vec2(3. * width + 2. * (gap + inset), size.y + 2. * inset));
    let buttons: [Response; 3] = std::array::from_fn(|i| {
        let start = row.left_top() + vec2(inset + i as f32 * (width + gap), inset);
        ui.interact(Rect::from_min_size(start, size), ui.scope_id().with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
    });
    if let Some(index) = select(ui, &buttons) {
        view.store.set_theme(OPTIONS[index].0);
    }
    let prefs = view.store.preferences();
    let target = buttons
        .iter()
        .position(Response::hovered)
        .or_else(|| buttons.iter().position(Response::has_focus));
    let palette = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    for (i, button) in buttons.iter().enumerate() {
        let (choice, key) = OPTIONS[i];
        let label = view.language.text(key);
        let active = prefs.theme == choice;
        button.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), active, label));
        if button.gained_focus() {
            button.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
        }
        if !ui.is_rect_visible(button.rect) {
            continue;
        }
        let rect = button.rect.with_max_y(button.rect.top() + height);
        let reveal = if choice == ThemeChoice::System {
            0.
        } else if prefs.reduce_motion {
            f32::from(target == Some(i))
        } else {
            let t = ui
                .ctx()
                .animate_bool_with_time(button.id.with("code"), target == Some(i), 0.22);
            t * t * (3. - 2. * t)
        };
        preview::paint(ui.painter(), rect, choice, reveal);
        if active || button.hovered() {
            let stroke = if active {
                (theme::FOCUS_RING, accent)
            } else {
                (1., palette.muted)
            };
            ui.painter().rect_stroke(
                rect.expand(theme::FOCUS_RING_OFFSET),
                preview::SWATCH_RADIUS + theme::FOCUS_RING_OFFSET,
                stroke,
                StrokeKind::Outside,
            );
        }
        let ink = if active || button.hovered() || button.has_focus() {
            palette.foreground
        } else {
            palette.muted
        };
        ui.painter().text(
            button.rect.center_bottom(),
            Align2::CENTER_BOTTOM,
            label,
            font.clone(),
            ink,
        );
        if button.has_focus() {
            let mark = button.rect.center_bottom() + vec2(0., theme::FOCUS_RING_OFFSET);
            ui.painter()
                .rect_filled(Rect::from_center_size(mark, vec2(22., theme::FOCUS_RING)), 1., accent);
        }
    }
}

fn select(ui: &Ui, buttons: &[Response; 3]) -> Option<usize> {
    if let Some(focused) = buttons.iter().position(Response::has_focus) {
        let direction = ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                Some(buttons.len() - 1)
            } else if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                Some(1)
            } else {
                None
            }
        });
        if let Some(direction) = direction {
            ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
            let index = (focused + direction) % buttons.len();
            buttons[index].request_focus();
            return Some(index);
        }
    }
    let index = buttons.iter().position(Response::clicked)?;
    buttons[index].request_focus();
    Some(index)
}
