//! Headless frames for tests: a window of a given size, display scale and zoom, and what the
//! accessibility tree says each frame drew.

use eframe::egui::{self, Event, Key, Modifiers, Pos2, RawInput, Rect, Ui, Vec2, ViewportId, ViewportInfo, accesskit};

/// A window that egui draws into without a screen.
pub struct Window {
    ctx: egui::Context,
    /// In points, after the display scale and the zoom.
    screen: Rect,
    native_pixels_per_point: f32,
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
        }
    }

    /// The window's size in points, as egui should see it.
    pub fn screen(&self) -> Rect {
        self.screen
    }

    /// Runs one frame with `events` and returns the widgets it drew.
    pub fn frame(&self, events: Vec<Event>, mut draw: impl FnMut(&mut Ui)) -> Vec<Widget> {
        let mut input = RawInput {
            screen_rect: Some(self.screen),
            events,
            ..RawInput::default()
        };
        input.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(self.native_pixels_per_point),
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
        output.drop_without_applying_deltas();
        widgets
    }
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
