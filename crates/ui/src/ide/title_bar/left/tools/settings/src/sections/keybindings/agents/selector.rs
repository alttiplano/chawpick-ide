use super::{AGENTS, logo::Logos};
use app_design::theme::{Accent, Palette};
use app_i18n::{Language, Text};
use app_preferences::Agent;
use egui::{Align2, Frame, Key, Popup, PopupCloseBehavior, ScrollArea};
use egui::{Color32, FontId, Rect, Response, Role, Sense, Shape, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};

const ROW_HEIGHT: f32 = 36.;
const LIST_HEIGHT: f32 = 6. * ROW_HEIGHT;

fn image(ui: &Ui, logos: &mut Logos, index: usize, rect: Rect) {
    if let Some(handle) = logos.get(ui, index) {
        ui.painter().image(
            handle.id(),
            rect,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}

pub(super) fn trigger(ui: &Ui, logos: &mut Logos, left: Rect, index: usize) -> Response {
    let accent = Accent::of(ui.ctx());
    let compact = left.width() < 128.;
    let side = left.width() - if compact { 10. } else { 20. };
    let profile = Rect::from_center_size(left.center(), Vec2::splat(side));
    let button = ui.interact(profile, ui.scope_id().with("agent_picker"), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&button));
    let name = AGENTS[index].1;
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, open, name));
    let painter = ui.painter();
    let border = if button.has_focus() {
        accent
    } else if open || button.hovered() {
        accent.gamma_multiply(0.65)
    } else {
        accent.gamma_multiply(0.32)
    };
    painter.rect_stroke(profile, 10, (1., border), StrokeKind::Inside);
    let caption = profile.with_min_y(profile.bottom() - if compact { 24. } else { 32. });
    let portrait = profile.with_max_y(caption.top());
    let tile = Rect::from_center_size(portrait.center() + vec2(0., 3.), Vec2::splat(portrait.height() * 0.8));
    image(ui, logos, index, tile);

    let text = if button.hovered() {
        crate::components::illuminated(ui)
    } else {
        Palette::of(ui.ctx()).foreground
    };
    let mut font = FontId::proportional(if compact { 12. } else { 16. });
    let mut label = painter.layout_no_wrap(name.to_owned(), font.clone(), text);
    let max_width = profile.width() - 28.;
    if label.size().x > max_width {
        font.size *= max_width / label.size().x;
        label = painter.layout_no_wrap(name.to_owned(), font, text);
    }
    let center = caption.center() - vec2(0., 1.);
    let start = center - vec2((label.size().x + 18.) / 2., label.size().y / 2.);
    let arrow = pos2(start.x + label.size().x + 12., center.y);
    painter.galley(start, label, text);
    let dy = if open { -2. } else { 2. };
    painter.add(Shape::line(
        vec![arrow + vec2(-4., -dy), arrow + vec2(0., dy), arrow + vec2(4., -dy)],
        (1.5, accent),
    ));
    button.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn popup(
    trigger: &Response,
    card_left: f32,
    logos: &mut Logos,
    query: &mut String,
    lang: Language,
    selected: Agent,
) -> Option<Agent> {
    let ctx = &trigger.ctx;
    let id = Popup::default_response_id(trigger);
    if !trigger.clicked() && !Popup::is_id_open(ctx, id) {
        return None;
    }
    let palette = Palette::of(ctx);
    let frame = Frame::popup(&ctx.global_style())
        .corner_radius(10)
        .inner_margin(10)
        .fill(palette.background.lerp_to_gamma(palette.foreground, 0.035))
        .stroke((1., palette.muted.gamma_multiply(0.36)));
    let popup = Popup::from_toggle_button_response(trigger)
        .anchor(trigger.rect.with_min_x(card_left))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(5.)
        .width(296.)
        .frame(frame);
    let response = popup.show(|ui| {
        ui.set_width(274.);
        if trigger.clicked() {
            query.clear();
        }
        let search = crate::components::search(ui, query, lang.text(Text::SearchAgents));
        if trigger.clicked() {
            search.request_focus();
        }
        let enter = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(5.);
        let filter = query.trim().to_lowercase();
        let mut matches = AGENTS
            .iter()
            .enumerate()
            .filter(|(_, (_, name, _))| filter.is_empty() || name.to_lowercase().contains(&filter))
            .peekable();
        let Some(&(first, _)) = matches.peek() else {
            ui.weak(lang.text(Text::NoSettings));
            return None;
        };
        let mut choice = enter.then_some(AGENTS[first].0);
        let mut list = ScrollArea::vertical()
            .id_salt("agents")
            .min_scrolled_height(LIST_HEIGHT)
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .animated(false);
        if trigger.clicked() || search.changed() {
            list = list.vertical_scroll_offset(0.);
        }
        list.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            for (index, &(agent, _, _)) in matches {
                if row(ui, logos, index, agent == selected) {
                    choice = Some(agent);
                }
            }
        });
        choice
    })?;
    if response.inner.is_some() {
        Popup::close_id(ctx, id);
    }
    if ctx.input(|i| i.key_pressed(Key::Escape))
        || response.inner.is_some() && !ctx.input(|i| i.pointer.primary_clicked())
    {
        trigger.request_focus();
    }
    response.inner
}

fn row(ui: &mut Ui, logos: &mut Logos, index: usize, selected: bool) -> bool {
    let (agent, name, _) = AGENTS[index];
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let button = ui.interact(rect, ui.scope_id().with(agent), Sense::click());
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    if button.gained_focus() {
        button.scroll_to_me(None);
    }
    if ui.is_rect_visible(rect) {
        let p = Palette::of(ui.ctx());
        let painter = ui.painter();
        if button.hovered() || button.has_focus() {
            painter.rect_filled(rect, 6, p.control_hover);
        }
        let center = rect.left_center();
        image(
            ui,
            logos,
            index,
            Rect::from_center_size(center + vec2(21., 0.), Vec2::splat(26.)),
        );
        painter.text(
            center + vec2(52., 0.),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(14.),
            p.foreground,
        );
        if selected {
            let tick = rect.right_center() - vec2(22., 0.);
            painter.add(Shape::line(
                vec![tick + vec2(-6., 0.), tick + vec2(-2., 4.), tick + vec2(6., -5.)],
                (2.5, Accent::of(ui.ctx())),
            ));
        }
    }
    button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
