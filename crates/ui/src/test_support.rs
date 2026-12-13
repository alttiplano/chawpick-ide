use std::cell::Cell;

use eframe::egui::{
    self, CursorIcon, Event, Key, Modifiers, Pos2, RawInput, Rect, Ui, Vec2, ViewportCommand, ViewportId, ViewportInfo,
    accesskit,
};

pub struct Window {
    ctx: egui::Context,
    // Logical points after display scaling and zoom.
    screen: Rect,
    native_pixels_per_point: f32,
    maximized: Cell<bool>,
}

impl Window {
    /// Creates a headless window with a physical size in pixels and independent UI zoom.
    pub fn new(physical: Vec2, scale: f32, zoom: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // set_zoom_factor would rescale egui's placeholder screen on the first pass.
        ctx.options_mut(|options| options.zoom_factor = zoom);
        Self {
            ctx,
            screen: Rect::from_min_size(Pos2::ZERO, physical / (scale * zoom)),
            native_pixels_per_point: scale,
            maximized: Cell::new(false),
        }
    }

    pub fn set_maximized(&self, maximized: bool) {
        self.maximized.set(maximized);
    }

    pub fn screen(&self) -> Rect {
        self.screen
    }

    pub fn frame(&self, events: Vec<Event>, draw: impl FnMut(&mut Ui)) -> Vec<Widget> {
        self.run(events, draw).widgets
    }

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
            // Ignore the theme command egui emits on startup.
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

// ----------------------------- MARK: Frame output

pub struct Output {
    pub widgets: Vec<Widget>,
    pub commands: Vec<ViewportCommand>,
    pub cursor: CursorIcon,
}

#[derive(Debug)]
pub struct Widget {
    pub role: accesskit::Role,
    /// Full accessible text, including any visually truncated suffix.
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

pub fn find<'a>(widgets: &'a [Widget], text: &str) -> &'a Widget {
    widgets
        .iter()
        .find(|widget| widget.text == text)
        .unwrap_or_else(|| panic!("no widget says {text:?} in {widgets:#?}"))
}

pub fn press(key: Key) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}
