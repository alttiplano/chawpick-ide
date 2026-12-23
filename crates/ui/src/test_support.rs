use std::cell::Cell;
use std::time::Duration;

use app_audio::Loudness;
use eframe::egui::epaint::ClippedShape;
use eframe::egui::{
    self, Color32, CursorIcon, Event, Key, Modifiers, Pos2, RawInput, Rect, Rgba, Theme, Ui, Vec2, ViewportCommand,
    ViewportId, ViewportInfo, accesskit,
};

pub struct Window {
    ctx: egui::Context,
    // Logical points after display scaling and zoom.
    screen: Rect,
    native_pixels_per_point: f32,
    maximized: Cell<bool>,
    minimized: Cell<bool>,
    occluded: Cell<bool>,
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
            minimized: Cell::new(false),
            occluded: Cell::new(false),
        }
    }

    pub fn set_maximized(&self, maximized: bool) {
        self.maximized.set(maximized);
    }

    pub fn set_minimized(&self, minimized: bool) {
        self.minimized.set(minimized);
    }

    pub fn set_occluded(&self, occluded: bool) {
        self.occluded.set(occluded);
    }

    pub fn set_theme(&self, theme: Theme) {
        self.ctx.set_theme(theme);
    }

    pub fn resize(&mut self, physical: Vec2, scale: f32, zoom: f32) {
        self.ctx.options_mut(|options| options.zoom_factor = zoom);
        self.screen = Rect::from_min_size(Pos2::ZERO, physical / (scale * zoom));
        self.native_pixels_per_point = scale;
    }

    pub fn screen(&self) -> Rect {
        self.screen
    }

    pub fn frame(&self, events: Vec<Event>, draw: impl FnMut(&mut Ui)) -> Vec<Widget> {
        self.run(events, draw).widgets
    }

    pub fn run(&self, events: Vec<Event>, draw: impl FnMut(&mut Ui)) -> Output {
        self.run_inner(None, events, draw)
    }

    pub fn run_at(&self, time: f64, events: Vec<Event>, draw: impl FnMut(&mut Ui)) -> Output {
        self.run_inner(Some(time), events, draw)
    }

    fn run_inner(&self, time: Option<f64>, events: Vec<Event>, mut draw: impl FnMut(&mut Ui)) -> Output {
        let mut input = RawInput {
            screen_rect: Some(self.screen),
            time,
            events,
            ..RawInput::default()
        };
        input.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(self.native_pixels_per_point),
                maximized: Some(self.maximized.get()),
                minimized: Some(self.minimized.get()),
                occluded: Some(self.occluded.get()),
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
        let viewport = output.viewport_output.remove(&ViewportId::ROOT);
        let repaint_delay = viewport.as_ref().map_or(Duration::MAX, |vp| vp.repaint_delay);
        let commands = viewport
            .map(|viewport| viewport.commands)
            .unwrap_or_default()
            .into_iter()
            // Ignore the theme command egui emits on startup.
            .filter(|command| !matches!(command, ViewportCommand::SetTheme(_)))
            .collect();
        let cursor = output.platform_output.cursor_icon;
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        Output {
            widgets,
            commands,
            cursor,
            repaint_delay,
            shapes,
        }
    }
}

// ----------------------------- MARK: Sound

/// Stands in for `app_audio::Sound`, so tests never open a device and can see what was asked.
pub struct Sound {
    pub music_paused: bool,
    pub language_changes: usize,
    /// Every preview asked for, in order.
    pub played: Vec<&'static [u8]>,
    /// How loud the preview sounds. The test sets it, and clears it when the voice ends.
    pub loudness: Option<Loudness>,
}

impl Sound {
    pub fn new(music_paused: bool) -> Self {
        Self {
            music_paused,
            language_changes: 0,
            played: Vec::new(),
            loudness: None,
        }
    }

    pub fn set_music_paused(&mut self, paused: bool) {
        self.music_paused = paused;
    }

    pub fn fade_out(&mut self) {
        self.music_paused = true;
    }

    pub fn play_language_change(&mut self) {
        self.language_changes += 1;
    }

    pub fn play_preview(&mut self, sound: &'static [u8]) {
        self.played.push(sound);
        self.loudness = Some(Loudness::default());
    }

    pub fn stop_preview(&mut self) {
        self.loudness = None;
    }

    pub fn preview(&self) -> Option<Loudness> {
        self.loudness
    }
}

// ----------------------------- MARK: Frame output

pub struct Output {
    pub widgets: Vec<Widget>,
    pub commands: Vec<ViewportCommand>,
    pub cursor: CursorIcon,
    pub repaint_delay: Duration,
    pub shapes: Vec<ClippedShape>,
}

#[derive(Debug)]
pub struct Widget {
    pub role: accesskit::Role,
    /// Full accessible text, including any visually truncated suffix.
    pub text: String,
    pub description: Option<String>,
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
            description: node.description().map(str::to_owned),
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

// WCAG contrast ratio from relative luminance.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color: Color32| {
        let linear = Rgba::from(color);
        0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
