//! Headless frames for tests: a window of a given size, display scale and zoom, what the
//! accessibility tree says each frame drew, and what each frame asked of the window.

use std::cell::Cell;

use eframe::egui::{
    self, CursorIcon, Event, Key, Modifiers, Pos2, RawInput, Rect, Ui, Vec2, ViewportCommand, ViewportId, ViewportInfo,
    accesskit,
};

/// A window that egui draws into without a screen.
pub struct Window {
    ctx: egui::Context,
    /// In points, after the display scale and the zoom.
    screen: Rect,
    native_pixels_per_point: f32,
    maximized: Cell<bool>,
}

impl Window {
    /// A window `physical` pixels in size on a display that scales by `scale`, with egui's own zoom
    /// (Ctrl + Plus) at `zoom`.
    pub fn new(physical: Vec2, scale: f32, zoom: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // Set directly: `set_zoom_factor` waits for the next pass and then rescales the previous
        // pass's screen, which before the first pass is egui's placeholder.
        ctx.options_mut(|options| options.zoom_factor = zoom);
        Self {
            ctx,
            screen: Rect::from_min_size(Pos2::ZERO, physical / (scale * zoom)),
            native_pixels_per_point: scale,
            maximized: Cell::new(false),
        }
    }

    /// Whether the system says the window is maximized, from the next frame on.
    pub fn set_maximized(&self, maximized: bool) {
        self.maximized.set(maximized);
    }

    /// The window's size in points, as egui should see it.
    pub fn screen(&self) -> Rect {
        self.screen
    }

    /// Runs one frame with `events` and returns the widgets it drew.
    pub fn frame(&self, events: Vec<Event>, draw: impl FnMut(&mut Ui)) -> Vec<Widget> {
        self.run(events, draw).widgets
    }

    /// Runs one frame with `events` and returns all it gave back.
    pub fn run(&self, events: Vec<Event>, mut draw: impl FnMut(&mut Ui)) -> Output {
        let mut input = RawInput {
            screen_rect: Some(self.screen),
            events,
            ..RawInput::default()
        };
        input.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(self.native_pixels_per_point),
                maximized: Some(self.maximized.get()),
                ..ViewportInfo::default()
            },
        );
        let mut output = self.ctx.run_ui(input, |ui| draw(ui));
        let widgets = output
            .platform_output
            .accesskit_update
            .take()
            .map(|update| {
                update
                    .nodes
                    .into_iter()
                    .filter_map(|(_, node)| Widget::from_node(&node))
                    .collect()
            })
            .unwrap_or_default();
        let commands = output
            .viewport_output
            .remove(&ViewportId::ROOT)
            .map(|viewport| viewport.commands)
            .unwrap_or_default()
            .into_iter()
            // egui's own, on the first frame.
            .filter(|command| !matches!(command, ViewportCommand::SetTheme(_)))
            .collect();
        let cursor = output.platform_output.cursor_icon;
        output.drop_without_applying_deltas();
        Output {
            widgets,
            commands,
            cursor,
        }
    }
}

/// What one frame gave back.
pub struct Output {
    pub widgets: Vec<Widget>,
    /// What the frame asked the window to do, such as to close.
    pub commands: Vec<ViewportCommand>,
    pub cursor: CursorIcon,
}

/// A widget as the accessibility tree sees it.
#[derive(Debug)]
pub struct Widget {
    pub role: accesskit::Role,
    /// Its whole text, even when the screen shows it cut short.
    pub text: String,
    /// In points.
    pub rect: Rect,
}

impl Widget {
    fn from_node(node: &accesskit::Node) -> Option<Self> {
        let text = node.label().or_else(|| node.value())?.to_owned();
        let bounds = node.bounds()?;
        Some(Self {
            role: node.role(),
            text,
            rect: Rect::from_min_max(
                Pos2::new(bounds.x0 as f32, bounds.y0 as f32),
                Pos2::new(bounds.x1 as f32, bounds.y1 as f32),
            ),
        })
    }
}

/// The widget whose whole text is `text`.
pub fn find<'a>(widgets: &'a [Widget], text: &str) -> &'a Widget {
    widgets
        .iter()
        .find(|widget| widget.text == text)
        .unwrap_or_else(|| panic!("no widget says {text:?} in {widgets:#?}"))
}

/// A key going down, as the keyboard sends it.
pub fn press(key: Key) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}
