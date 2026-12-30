use super::Side;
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
        let response = panel
            .resizable(true)
            .show_separator_line(false)
            .default_size(requested)
            .size_range(min..=self.max)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                contents(ui)
            });
        let bounds = response.response.rect;
        // Above the workspace painted later, below foreground popups.
        ui.ctx()
            .layer_painter(LayerId::new(Order::Middle, ui.scope_id().with("panel_shadows")))
            .add(shadow(ui.ctx().theme(), bounds, side));
        let actual = bounds.size()[axis];
        if (actual - requested).abs() >= 0.5 && resize_finished(ui, id) {
            *saved = Some(actual.round() as u16);
        }
        response.inner
    }
}

pub(super) fn shadow(theme: Theme, bounds: Rect, side: Option<Side>) -> Mesh {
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

fn resize_finished(ui: &Ui, panel: egui::Id) -> bool {
    // egui 0.38.1 registers the splitter under this child ID of the panel.
    let splitter = panel.with("__resize");
    ui.ctx().drag_stopped_id() == Some(splitter)
        || ui.input(|input| {
            [Action::Increment, Action::Decrement, Action::SetValue]
                .into_iter()
                .any(|action| input.has_accesskit_action_request(splitter, action))
        })
}
