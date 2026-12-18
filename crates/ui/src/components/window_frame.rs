use app_i18n::{Language, Text};
use eframe::egui;
use eframe::egui::emath::GuiRounding;
use eframe::egui::viewport::ResizeDirection;
use eframe::egui::{
    Color32, CursorIcon, Id, Painter, PointerButton, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    ViewportCommand, WidgetInfo, pos2,
};

use crate::theme::{self, Palette};

pub const NATIVE_TITLE_BAR: bool = cfg!(target_os = "macos");

pub const BAR_HEIGHT: f32 = if NATIVE_TITLE_BAR {
    0.0
} else {
    theme::WINDOW_BAR_HEIGHT
};

/// Space between the Close button and the window's right edge, matching the onboarding frame corner.
const CONTROLS_RIGHT_INSET: f32 = if NATIVE_TITLE_BAR {
    0.0
} else {
    theme::FRAME_MARGIN - theme::WINDOW_BUTTON_SIZE.x / 2.0
};

/// The room minimize, maximize and close take at the right end of the bar.
const CONTROLS_WIDTH: f32 = if NATIVE_TITLE_BAR {
    0.0
} else {
    3.0 * theme::WINDOW_BUTTON_SIZE.x
};

/// Left edge of the window button cluster inside `bar`.
pub fn controls_left(bar: Rect) -> f32 {
    bar.right() - CONTROLS_RIGHT_INSET - CONTROLS_WIDTH
}

// ----------------------------- MARK: Title bar

/// Returns the bar bounds when a modal needs to draw the controls on its layer.
pub fn editor_bar(ui: &mut Ui, language: Language, modal_open: bool, actions: impl FnOnce(&mut Ui)) -> Option<Rect> {
    if NATIVE_TITLE_BAR {
        return None;
    }
    egui::Panel::top("window_bar")
        .exact_size(BAR_HEIGHT)
        .show_separator_line(false)
        .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(0))
        .show(ui, |ui| {
            let bar = ui.max_rect();
            if modal_open {
                return Some(bar);
            }
            drag_area(ui, bar);
            let mut tools = bar;
            tools.max.x = controls_left(bar) - theme::BUTTON_GAP;
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(tools)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                actions,
            );
            controls(ui, bar, language);
            None
        })
        .inner
}

/// Keep the frame interactive while the modal blocks the editor.
pub fn above_modal(ui: &mut Ui, bar: Rect, language: Language, layer: egui::LayerId) {
    let mut overlay = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(bar));
    overlay.painter().rect_filled(bar, 0.0, ui.visuals().panel_fill);
    drag_area(&mut overlay, bar);
    controls(&mut overlay, bar, language);
    resize_edges(&mut overlay);
}

/// Register before the content so overlapping widgets receive clicks first.
pub fn drag_area(ui: &mut Ui, bar: Rect) {
    if NATIVE_TITLE_BAR {
        return;
    }
    let response = ui.interact(bar, Id::unique("window_drag_area"), Sense::CLICK | Sense::DRAG);
    if response.double_clicked() {
        let maximized = is_maximized(ui);
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Register after the content to keep the window buttons last in tab order.
pub fn controls(ui: &mut Ui, bar: Rect, language: Language) {
    if NATIVE_TITLE_BAR {
        return;
    }
    let palette = Palette::of(ui.ctx());
    let middle = if is_maximized(ui) {
        Button::Restore
    } else {
        Button::Maximize
    };
    let size = theme::WINDOW_BUTTON_SIZE;
    let top = bar.center().y - size.y / 2.0;
    let start = controls_left(bar);
    for (index, button) in [Button::Minimize, middle, Button::Close].into_iter().enumerate() {
        let left = start + size.x * index as f32;
        let rect = Rect::from_min_size(pos2(left, top), size).round_to_pixels(ui.pixels_per_point());
        if window_button(ui, rect, button, palette, language).clicked() {
            ui.ctx().send_viewport_cmd(button.command());
        }
    }
}

// ----------------------------- MARK: Resize handles

/// Register last so resize handles take priority along the window boundary.
pub fn resize_edges(ui: &mut Ui) {
    if NATIVE_TITLE_BAR {
        return;
    }
    let fills_screen = ui.input(|input| {
        let viewport = input.viewport();
        viewport.maximized.unwrap_or(false) || viewport.fullscreen.unwrap_or(false)
    });
    if fills_screen {
        return;
    }
    let window = ui.ctx().viewport_rect();
    let edge = theme::RESIZE_EDGE;
    let bands = [
        (Side::Top, window.with_max_y(window.top() + edge)),
        (Side::Bottom, window.with_min_y(window.bottom() - edge)),
        (Side::Left, window.with_max_x(window.left() + edge)),
        (Side::Right, window.with_min_x(window.right() - edge)),
    ];
    for (side, band) in bands {
        // A drag on the edge must not activate a button beneath it.
        let response = ui.interact(band, Id::unique(("window_resize_edge", side)), Sense::DRAG);
        let Some(pointer) = response.hover_pos().or(response.interact_pointer_pos()) else {
            continue;
        };
        let direction = direction_at(window, side, pointer);
        ui.ctx().set_cursor_icon(cursor(direction));
        if response.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

/// False while the window is minimized or covered, when animations can rest.
pub fn is_visible(ui: &Ui) -> bool {
    ui.input(|input| {
        let viewport = input.viewport();
        viewport.minimized != Some(true) && viewport.occluded != Some(true)
    })
}

fn is_maximized(ui: &Ui) -> bool {
    ui.input(|input| input.viewport().maximized.unwrap_or(false))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

fn direction_at(window: Rect, side: Side, pointer: Pos2) -> ResizeDirection {
    use ResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};
    let corner = theme::RESIZE_CORNER;
    let west = pointer.x < window.left() + corner;
    let east = pointer.x > window.right() - corner;
    let north = pointer.y < window.top() + corner;
    let south = pointer.y > window.bottom() - corner;
    match side {
        Side::Top if west => NorthWest,
        Side::Top if east => NorthEast,
        Side::Top => North,
        Side::Bottom if west => SouthWest,
        Side::Bottom if east => SouthEast,
        Side::Bottom => South,
        Side::Left if north => NorthWest,
        Side::Left if south => SouthWest,
        Side::Left => West,
        Side::Right if north => NorthEast,
        Side::Right if south => SouthEast,
        Side::Right => East,
    }
}

fn cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
    }
}

// ----------------------------- MARK: Window buttons

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Button {
    fn command(self) -> ViewportCommand {
        match self {
            Self::Minimize => ViewportCommand::Minimized(true),
            Self::Maximize => ViewportCommand::Maximized(true),
            Self::Restore => ViewportCommand::Maximized(false),
            Self::Close => ViewportCommand::Close,
        }
    }

    fn label(self) -> Text {
        match self {
            Self::Minimize => Text::Minimize,
            Self::Maximize => Text::Maximize,
            Self::Restore => Text::Restore,
            Self::Close => Text::Close,
        }
    }

    // Share the ID so focus survives a maximize or restore.
    fn id(self) -> Id {
        Id::unique(match self {
            Self::Minimize => "window_minimize",
            Self::Maximize | Self::Restore => "window_maximize",
            Self::Close => "window_close",
        })
    }
}

fn window_button(ui: &mut Ui, rect: Rect, button: Button, palette: &Palette, language: Language) -> Response {
    let label = language.text(button.label());
    let close = button == Button::Close;
    let (response, color) = frame_button(ui, rect, button.id(), label, palette, close);
    if let Some(color) = color {
        icon(ui.painter(), rect.center(), button, color, ui.pixels_per_point());
    }
    response
}

/// Another title bar button in the window buttons' style. Returns the icon color while visible.
pub fn bar_button(ui: &mut Ui, rect: Rect, id: Id, label: &str) -> (Response, Option<Color32>) {
    frame_button(ui, rect, id, label, Palette::of(ui.ctx()), false)
}

fn frame_button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    label: &str,
    palette: &Palette,
    close: bool,
) -> (Response, Option<Color32>) {
    // Capture drags so the window stays put when a drag starts on a button.
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if !ui.is_rect_visible(rect) {
        return (response, None);
    }

    let pressed = response.is_pointer_button_down_on();
    let lit = pressed || response.hovered();
    let painter = ui.painter();
    let shape = rect.shrink2(theme::WINDOW_BUTTON_INSET);
    if lit {
        let fill = match (close, pressed) {
            (true, true) => palette.close_pressed,
            (true, false) => palette.close,
            (false, true) => palette.control_pressed,
            (false, false) => palette.control_hover,
        };
        painter.rect_filled(shape, theme::WINDOW_BUTTON_ROUNDING, fill);
    }
    if response.has_focus() {
        let stroke = Stroke::new(theme::FOCUS_RING, palette.foreground);
        painter.rect_stroke(shape, theme::WINDOW_BUTTON_ROUNDING, stroke, StrokeKind::Inside);
    }
    let color = match (close && lit, lit || response.has_focus()) {
        (true, _) => palette.on_close,
        (false, true) => palette.foreground,
        (false, false) => palette.muted,
    };
    (response, Some(color))
}

// Snap strokes to physical pixels to keep thin icons sharp at fractional scales.
fn icon(painter: &Painter, center: Pos2, button: Button, color: Color32, ppp: f32) {
    let line = ppp.round().max(1.0) / ppp;
    let square = icon_square(center, ppp);
    let stroke = Stroke::new(line, color);
    let bar = |painter: &Painter, min: Pos2, max: Pos2| painter.rect_filled(Rect::from_min_max(min, max), 0.0, color);
    match button {
        Button::Minimize => {
            let y = square.center().y.round_to_pixels(ppp);
            bar(painter, pos2(square.left(), y), pos2(square.right(), y + line));
        }
        Button::Maximize => {
            painter.rect_stroke(square, 0.0, stroke, StrokeKind::Inside);
        }
        Button::Restore => {
            let step = (2.0 * ppp).round() / ppp;
            let front = Rect::from_min_max(
                pos2(square.left(), square.top() + step),
                pos2(square.right() - step, square.bottom()),
            );
            painter.rect_stroke(front, 0.0, stroke, StrokeKind::Inside);
            let (left, top) = (square.left() + step, square.top());
            let (right, bottom) = (square.right(), square.bottom() - step);
            bar(painter, pos2(left, top), pos2(right, top + line));
            bar(painter, pos2(right - line, top), pos2(right, bottom));
            bar(painter, pos2(left, top), pos2(left + line, front.top()));
            bar(painter, pos2(front.right(), bottom - line), pos2(right, bottom));
        }
        Button::Close => {
            painter.line_segment([square.left_top(), square.right_bottom()], stroke);
            painter.line_segment([square.right_top(), square.left_bottom()], stroke);
        }
    }
}

fn icon_square(center: Pos2, ppp: f32) -> Rect {
    let side = (theme::WINDOW_ICON * ppp).round() / ppp;
    Rect::from_min_size(
        (center - Vec2::splat(side / 2.0)).round_to_pixels(ppp),
        Vec2::splat(side),
    )
}

// ----------------------------- MARK: Frame interaction tests

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;
    use crate::test_support::{Window, find, press};
    use eframe::egui::{Event, Key, Modifiers, vec2};

    const SIZE: Vec2 = vec2(1200.0, 760.0);

    fn draw(ui: &mut Ui) {
        let bar = Rect::from_min_size(Pos2::ZERO, vec2(ui.max_rect().width(), theme::WINDOW_BAR_HEIGHT));
        drag_area(ui, bar);
        controls(ui, bar, Language::English);
        resize_edges(ui);
    }

    fn pointer(pos: Pos2, pressed: Option<bool>) -> Vec<Event> {
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        events
    }

    // A click spans hover, press and release frames.
    fn click(window: &Window, pos: Pos2) -> Vec<ViewportCommand> {
        [None, Some(true), Some(false)]
            .into_iter()
            .flat_map(|pressed| window.run(pointer(pos, pressed), draw).commands)
            .collect()
    }

    fn drag(window: &Window, from: Pos2, to: Pos2) -> Vec<ViewportCommand> {
        let mut commands = window.run(pointer(from, None), draw).commands;
        commands.extend(window.run(pointer(from, Some(true)), draw).commands);
        commands.extend(window.run(pointer(to, None), draw).commands);
        commands.extend(window.run(pointer(to, Some(false)), draw).commands);
        commands
    }

    #[test]
    fn the_buttons_name_what_they_do_in_every_language() {
        for language in Language::ALL {
            for maximized in [false, true] {
                let window = Window::new(SIZE, 1.0, 1.0);
                window.set_maximized(maximized);
                let widgets = window.frame(Vec::new(), |ui| {
                    let bar = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 32.0));
                    controls(ui, bar, language);
                });
                let middle = if maximized { Text::Restore } else { Text::Maximize };
                let names = [Text::Minimize, middle, Text::Close].map(|text| language.text(text));
                let rects = names.map(|name| find(&widgets, name).rect);
                assert_eq!(rects[2].right(), 1200.0 - CONTROLS_RIGHT_INSET, "{language:?}");
                assert!(rects[0].right() <= rects[1].left() && rects[1].right() <= rects[2].left());
                for rect in rects {
                    assert_eq!(rect.size(), theme::WINDOW_BUTTON_SIZE);
                    assert_eq!(rect.center().y, 16.0);
                }
            }
        }
    }

    #[test]
    fn each_button_asks_the_window_to_do_its_part() {
        let window = Window::new(SIZE, 1.0, 1.0);
        let widgets = window.frame(Vec::new(), draw);
        let at = |name: &str| find(&widgets, name).rect.center();
        assert_eq!(click(&window, at("Minimize")), [ViewportCommand::Minimized(true)]);
        assert_eq!(click(&window, at("Maximize")), [ViewportCommand::Maximized(true)]);
        assert_eq!(click(&window, at("Close")), [ViewportCommand::Close]);

        window.set_maximized(true);
        let widgets = window.frame(Vec::new(), draw);
        assert_eq!(
            click(&window, find(&widgets, "Restore").rect.center()),
            [ViewportCommand::Maximized(false)]
        );
    }

    #[test]
    fn the_update_dialog_leaves_window_controls_and_edges_active() {
        use crate::update_dialog::Updates;

        let window = Window::new(SIZE, 1.0, 1.0);
        let mut updates = Updates::new();
        let mut frame = |events| {
            let mut dismissed = false;
            let output = window.run(events, |ui| {
                let bar = editor_bar(ui, Language::English, true, |_| {}).unwrap();
                egui::CentralPanel::default().show(ui, |_| {});
                let dialog = updates.show(ui.ctx(), Language::English, theme::MotionPreference::Reduced, false);
                dismissed |= dialog.should_close() || dialog.inner.is_some();
                above_modal(ui, bar, Language::English, dialog.response.layer_id);
            });
            (output.commands, dismissed)
        };
        // Let the modal finish its sizing pass before interacting.
        frame(Vec::new());
        frame(Vec::new());
        let bar = pos2(400.0, 16.0);
        let cases = [
            (pos2(1104.0, 16.0), ViewportCommand::Minimized(true)),
            (pos2(1140.0, 16.0), ViewportCommand::Maximized(true)),
            (pos2(1176.0, 16.0), ViewportCommand::Close),
            (pos2(1.0, 200.0), ViewportCommand::BeginResize(ResizeDirection::West)),
            (bar, ViewportCommand::StartDrag),
        ];
        for (pos, expected) in cases {
            let end = if pos == bar { pos + vec2(40.0, 20.0) } else { pos };
            let mut commands = Vec::new();
            for events in [
                pointer(pos, None),
                pointer(pos, Some(true)),
                pointer(end, None),
                pointer(end, Some(false)),
            ] {
                let (actions, dismissed) = frame(events);
                assert!(!dismissed);
                commands.extend(actions);
            }
            assert_eq!(commands, [expected]);
        }
        let backdrop = pos2(100.0, 200.0);
        frame(pointer(backdrop, None));
        frame(pointer(backdrop, Some(true)));
        assert!(frame(pointer(backdrop, Some(false))).1);
        assert!(frame(press(Key::Escape)).1);
    }

    #[test]
    fn dragging_the_empty_bar_moves_the_window() {
        let window = Window::new(SIZE, 1.0, 1.0);
        let commands = drag(&window, pos2(600.0, 16.0), pos2(640.0, 40.0));
        assert_eq!(commands, [ViewportCommand::StartDrag]);
    }

    #[test]
    fn a_double_click_on_the_empty_bar_maximizes_or_restores() {
        for (maximized, expected) in [(false, true), (true, false)] {
            let window = Window::new(SIZE, 1.0, 1.0);
            window.set_maximized(maximized);
            let twice = [click(&window, pos2(600.0, 16.0)), click(&window, pos2(600.0, 16.0))].concat();
            assert_eq!(twice, [ViewportCommand::Maximized(expected)]);
        }
    }

    #[test]
    fn dragging_from_a_button_neither_moves_the_window_nor_presses_it() {
        let window = Window::new(SIZE, 1.0, 1.0);
        let close = find(&window.frame(Vec::new(), draw), "Close").rect.center();
        assert_eq!(drag(&window, close, close - vec2(80.0, 0.0)), []);
    }

    #[test]
    fn the_edges_resize_the_window_and_never_press_what_lies_under_them() {
        let window = Window::new(SIZE, 1.0, 1.0);
        let cases = [
            (pos2(600.0, 2.0), ResizeDirection::North),
            (pos2(600.0, 758.0), ResizeDirection::South),
            (pos2(2.0, 300.0), ResizeDirection::West),
            (pos2(1198.0, 300.0), ResizeDirection::East),
            (pos2(2.0, 2.0), ResizeDirection::NorthWest),
            (pos2(8.0, 2.0), ResizeDirection::NorthWest),
            (pos2(2.0, 750.0), ResizeDirection::SouthWest),
            // On top of the close button.
            (pos2(1198.0, 8.0), ResizeDirection::NorthEast),
            (pos2(1190.0, 2.0), ResizeDirection::NorthEast),
            (pos2(1198.0, 758.0), ResizeDirection::SouthEast),
        ];
        for (pos, direction) in cases {
            assert_eq!(
                click(&window, pos),
                [ViewportCommand::BeginResize(direction)],
                "at {pos:?}"
            );
        }
    }

    #[test]
    fn the_pointer_shows_which_way_an_edge_resizes() {
        let window = Window::new(SIZE, 1.0, 1.0);
        // egui hit-tests against the previous frame.
        window.run(Vec::new(), draw);
        let output = window.run(pointer(pos2(1198.0, 300.0), None), draw);
        assert_eq!(output.cursor, CursorIcon::ResizeEast);
        let output = window.run(pointer(pos2(600.0, 300.0), None), draw);
        assert_eq!(output.cursor, CursorIcon::Default);
    }

    #[test]
    fn a_maximized_window_has_no_edges_to_resize() {
        let window = Window::new(SIZE, 1.0, 1.0);
        window.set_maximized(true);
        assert_eq!(click(&window, pos2(1176.0, 4.0)), [ViewportCommand::Close]);
        assert_eq!(click(&window, pos2(2.0, 300.0)), []);
    }

    #[test]
    fn the_keyboard_reaches_every_button() {
        let window = Window::new(SIZE, 1.0, 1.0);
        let (tab, enter) = (press(Key::Tab), press(Key::Enter));
        let mut seen = Vec::new();
        for _ in 0..3 {
            window.run(tab.clone(), draw);
            seen.extend(window.run(enter.clone(), draw).commands);
        }
        let expected = [
            ViewportCommand::Minimized(true),
            ViewportCommand::Maximized(true),
            ViewportCommand::Close,
        ];
        assert_eq!(seen, expected);
    }

    #[test]
    fn icons_land_on_whole_pixels_at_any_scale() {
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
            let square = icon_square(pos2(17.3, 11.9), ppp);
            for value in [square.left(), square.top(), square.right(), square.bottom()] {
                let pixels = value * ppp;
                assert!((pixels - pixels.round()).abs() < 1e-3, "{value} at {ppp}");
            }
            assert!((square.width() - theme::WINDOW_ICON).abs() <= 0.5 / ppp, "at {ppp}");
        }
    }
}
