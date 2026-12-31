use super::Side;
use app_design::theme::{Accent, Palette};
use eframe::egui::{self, Color32, LayerId, Mesh, Order, Rect, Theme, Ui, accesskit::Action, vec2};

pub(super) const SIDE_MIN: f32 = 160.;
pub(super) const CENTER_MIN: f32 = 160.;

pub(super) struct Size {
    pub id: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
}

impl Size {
    pub(super) fn show<R>(
        &self,
        ui: &mut Ui,
        side: Option<Side>,
        animate: bool,
        saved: &mut Option<u16>,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let (panel, axis) = match side {
            Some(side) => (side.panel(self.id), 0),
            None => (egui::Panel::bottom(self.id), 1),
        };
        let id = ui.scope_id().with(self.id);
        let min = self.min.min(self.max);
        let requested = saved.map_or(self.default, f32::from).clamp(min, self.max);

        // egui prefers its cached outer size over default_size, even after a profile
        // switch or a temporary clamp in a smaller window.
        if egui::PanelState::load(ui, id).is_some_and(|state| (state.size()[axis] - requested).abs() > 0.01) {
            ui.data_mut(|data| data.remove::<egui::PanelState>(id));
        }
        // egui 0.38.1 registers the splitter under this child ID of the panel.
        let splitter = id.with("__resize");
        let handle = ui.ctx().read_response(splitter);
        let pressed = handle.as_ref().is_some_and(egui::Response::is_pointer_button_down_on);
        let hovered = handle.as_ref().is_some_and(egui::Response::hovered);
        // show_separator_line(false) hides only the idle stroke. Suppress egui's
        // highlight on the splitter while preserving the panel contents' style.
        let style = ui.style().clone();
        if hovered || pressed {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.hovered.fg_stroke = egui::Stroke::NONE;
            widgets.active.fg_stroke = egui::Stroke::NONE;
        }
        let response = panel
            .resizable(true)
            .show_separator_line(false)
            .default_size(requested)
            .size_range(min..=self.max)
            .show(ui, |ui| {
                ui.set_style(style.clone());
                ui.set_min_size(ui.available_size());
                contents(ui)
            });
        ui.set_style(style);
        let bounds = response.response.rect;
        // Above the workspace painted later, below foreground popups.
        let painter = ui
            .ctx()
            .layer_painter(LayerId::new(Order::Middle, ui.scope_id().with("panel_shadows")));
        painter.add(shadow(ui.ctx().theme(), bounds, side));
        let opacity = ui.ctx().animate_bool_with_time(
            splitter.with("grip"),
            hovered || pressed,
            if animate { 0.12 } else { 0. },
        );
        if opacity > 0. {
            let color = if pressed {
                Accent::of(ui.ctx())
            } else {
                Palette::of(ui.ctx()).muted
            };
            painter.add(highlight(bounds, side, color.gamma_multiply(opacity)));
        }
        let actual = bounds.size()[axis];
        if (actual - requested).abs() >= 0.5 && resize_finished(ui, splitter) {
            *saved = Some(actual.round() as u16);
        }
        response.inner
    }
}

fn shadow(theme: Theme, bounds: Rect, side: Option<Side>) -> Mesh {
    let (start, end, fade) = match side {
        Some(Side::Left) => (bounds.right_top(), bounds.right_bottom(), vec2(8., 0.)),
        Some(Side::Right) => (bounds.left_bottom(), bounds.left_top(), vec2(-8., 0.)),
        None => (bounds.left_top(), bounds.right_top(), vec2(0., -8.)),
    };
    let edge = Color32::from_black_alpha(if theme == Theme::Dark { 82 } else { 26 });
    let mut mesh = Mesh::default();
    mesh.colored_vertex(start, edge);
    mesh.colored_vertex(end, edge);
    mesh.colored_vertex(end + fade, Color32::TRANSPARENT);
    mesh.colored_vertex(start + fade, Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

fn highlight(bounds: Rect, side: Option<Side>, color: Color32) -> Mesh {
    let (edge, span, inward) = match side {
        Some(Side::Left) => (bounds.right_center(), vec2(0., bounds.height()), vec2(1., 0.)),
        Some(Side::Right) => (bounds.left_center(), vec2(0., bounds.height()), vec2(-1., 0.)),
        None => (bounds.center_top(), vec2(bounds.width(), 0.), vec2(0., -1.)),
    };
    let center = edge + inward * 1.5;
    let mut mesh = Mesh::default();
    // Feather both sides of the stroke while tapering it towards the transparent tips.
    for i in 0..=16 {
        let t = (i as f32 - 8.) / 8.;
        let pos = center + span * (0.45 * t);
        let strength = 1. - t * t;
        let ink = color.gamma_multiply(strength * strength);
        let radius = 0.5 + 0.7 * strength;
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos - inward * (radius + 0.5), Color32::TRANSPARENT);
        mesh.colored_vertex(pos - inward * (radius - 0.5), ink);
        mesh.colored_vertex(pos + inward * (radius - 0.5), ink);
        mesh.colored_vertex(pos + inward * (radius + 0.5), Color32::TRANSPARENT);
        if i > 0 {
            for j in base..base + 3 {
                mesh.add_triangle(j - 4, j - 3, j);
                mesh.add_triangle(j, j - 3, j + 1);
            }
        }
    }
    mesh
}

fn resize_finished(ui: &Ui, splitter: egui::Id) -> bool {
    ui.ctx().drag_stopped_id() == Some(splitter)
        || ui.input(|input| {
            [Action::Increment, Action::Decrement, Action::SetValue]
                .into_iter()
                .any(|action| input.has_accesskit_action_request(splitter, action))
        })
}
