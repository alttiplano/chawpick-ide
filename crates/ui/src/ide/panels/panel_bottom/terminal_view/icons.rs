use crate::ide::svg::paint_icon;
use app_i18n::Text;
use eframe::egui::{Color32, Pos2, Rect, TextureHandle, Ui, Vec2, emath::GuiRounding as _};

pub(super) struct Icons {
    pub(super) terminal: Icon,
    pub(super) add: Icon,
    pub(super) shells: Icon,
    pub(super) sessions: Icon,
    pub(super) expand: Icon,
    pub(super) restore: Icon,
    pub(super) hide: Icon,
    pub(super) trash: Icon,
}

macro_rules! panel_icon {
    ($label:ident, $file:literal) => {
        Icon {
            label: Text::$label,
            source: app_assets::icon!(concat!("layout/panels/bottom/", $file)),
            texture: None,
        }
    };
}

impl Default for Icons {
    fn default() -> Self {
        Self {
            terminal: panel_icon!(FontTerminal, "terminal.svg"),
            add: panel_icon!(TerminalNew, "new-terminal.svg"),
            shells: panel_icon!(TerminalShells, "chevron-down.svg"),
            sessions: panel_icon!(TerminalSessions, "sessions.svg"),
            expand: panel_icon!(TerminalExpand, "expand.svg"),
            restore: panel_icon!(TerminalRestore, "restore.svg"),
            hide: panel_icon!(HideBottomPanel, "hide.svg"),
            trash: panel_icon!(TerminalClose, "trash.svg"),
        }
    }
}

pub(super) struct Icon {
    pub(super) label: Text,
    source: &'static str,
    texture: Option<TextureHandle>,
}

impl Icon {
    pub(super) fn paint(&mut self, ui: &Ui, center: Pos2, tint: Color32) {
        let rect = Rect::from_center_size(center, Vec2::splat(16.)).round_to_pixels(ui.pixels_per_point());
        paint_icon(ui, &mut self.texture, self.source, 16., rect, tint);
    }
}

#[test]
fn panel_icons_render_at_each_scale_and_keep_resize_states_distinct() {
    let icons = Icons::default();
    for scale in [1., 1.5, 2.] {
        let render = |icon: &Icon| {
            let image = crate::ide::svg::render(icon.source, scale).expect("valid terminal SVG");
            assert_eq!(image.resolution(), [(16. * scale) as usize; 2]);
            assert_eq!(image.pixels()[0], Color32::TRANSPARENT);
            assert!(image.pixels().iter().any(|p| p.a() > 200));
            image
        };
        for icon in [
            &icons.terminal,
            &icons.add,
            &icons.shells,
            &icons.sessions,
            &icons.hide,
            &icons.trash,
        ] {
            render(icon);
        }
        let expand = render(&icons.expand);
        let restore = render(&icons.restore);
        assert_ne!(expand.pixels(), restore.pixels());
    }
}
