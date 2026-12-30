use super::{Find, Language, Mode, Text, Ui, egui, field};
use app_design::theme::{Accent, Palette};
use egui::{Rect, vec2};

const BUTTON: f32 = 28.;
const RADIUS: u8 = 8;

#[derive(Clone, Copy, Debug, Hash)]
pub(super) enum Action {
    Previous,
    Next,
    Jump,
    Close,
}

const ACTIONS: [Action; 4] = [Action::Previous, Action::Next, Action::Jump, Action::Close];

pub(super) fn owns(id: egui::Id) -> bool {
    id == field() || ACTIONS.iter().any(|action| id == field().with(action))
}

pub(super) fn had_focus(memory: &egui::Memory) -> bool {
    memory.had_focus_last_frame(field())
        || ACTIONS
            .iter()
            .any(|action| memory.had_focus_last_frame(field().with(action)))
}

pub(super) fn overlay(ui: &Ui, area: Rect, find: &mut Find, animate: bool) -> (egui::Area, f32) {
    let width = (area.width() - 16.).clamp(0., if find.mode == Mode::Find { 350. } else { 240. });
    let now = ui.input(|i| i.time);
    let start = find.opened_at.get_or_insert(now);
    if !animate {
        *start = now - 1.;
    }
    let progress = ((now - *start) / 0.12).clamp(0., 1.) as f32;
    if progress < 1. {
        ui.ctx().request_repaint();
    }
    let offset = 12. * (1. - app_design::motion::ease_out_cubic(progress));
    let overlay = egui::Area::new(field().with("overlay"))
        .order(egui::Order::Middle)
        .fixed_pos(area.right_top() + vec2(-width - 8., 8. - offset))
        .constrain(false)
        .fade_in(false)
        .default_size(vec2(width, 40.));
    (overlay, width)
}

pub(super) fn frame(ui: &Ui) -> egui::Frame {
    let palette = Palette::of(ui.ctx());
    egui::Frame::popup(ui.style())
        .fill(palette.background.lerp_to_gamma(palette.foreground, 0.035))
        .stroke((1., palette.control_pressed))
        .inner_margin(5)
        .corner_radius(RADIUS)
}

pub(super) fn paint_accent(ui: &Ui, rect: Rect) {
    // Clip the frame outline so the bend follows its lower-left corner exactly.
    let clip = rect
        .with_min_y(rect.top() + f32::from(RADIUS))
        .with_max_x(rect.left() + 22.);
    ui.painter_at(clip)
        .rect_stroke(rect, RADIUS, (1.3, Accent::of(ui.ctx())), egui::StrokeKind::Inside);
}

pub(super) fn input(ui: &mut Ui, lang: Language, find: &mut Find) -> (egui::text_edit::TextEditOutput, Rect) {
    let line = find.mode == Mode::Line;
    let palette = Palette::of(ui.ctx());
    ui.spacing_mut().item_spacing.x = 0.;
    ui.spacing_mut().interact_size.y = BUTTON;
    let buttons = BUTTON * if line { 2. } else { 3. };
    let count_width = if !line && ui.available_width() >= 280. { 80. } else { 0. };
    if ui.available_width() > buttons + 80. {
        let (_, rect) = ui.allocate_space(vec2(30., BUTTON));
        let center = rect.center();
        if line {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                "#",
                egui::FontId::proportional(17.),
                palette.muted,
            );
        } else {
            let stroke = (1.4, palette.muted);
            ui.painter().circle_stroke(center - vec2(1.5, 1.5), 5., stroke);
            ui.painter()
                .line_segment([center + vec2(2., 2.), center + vec2(6., 6.)], stroke);
        }
    }
    let out = egui::TextEdit::singleline(&mut find.query)
        .id(field())
        .frame(egui::Frame::NONE)
        .min_size(vec2(0., BUTTON))
        .align(egui::Align2::LEFT_CENTER)
        .hint_text(
            egui::RichText::new(lang.text(if line { Text::EditorGo } else { Text::EditorFind })).color(palette.muted),
        )
        .desired_width((ui.available_width() - buttons - count_width - 12.).max(1.))
        .char_limit(4096)
        .return_key(None)
        .show(ui);
    let (_, counter) = ui.allocate_space(vec2(count_width, BUTTON));
    let (_, divider) = ui.allocate_space(vec2(12., BUTTON));
    ui.painter().vline(
        divider.center().x,
        divider.shrink(5.).y_range(),
        (1., palette.control_pressed),
    );
    (out, counter)
}

pub(super) fn counter(ui: &Ui, rect: Rect, text: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::TextStyle::Small.resolve(ui.style()),
        Palette::of(ui.ctx()).muted,
    );
    if galley.size().x > rect.width() {
        return false;
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, Palette::of(ui.ctx()).muted);
    true
}

pub(super) fn button(ui: &mut Ui, lang: Language, action: Action, enabled: bool) -> bool {
    let label = lang.text(match action {
        Action::Previous => Text::NotePreviousMatch,
        Action::Next => Text::NoteNextMatch,
        Action::Jump => Text::EditorJump,
        Action::Close => Text::Close,
    });
    let (_, rect) = ui.allocate_space(vec2(BUTTON, BUTTON));
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(rect, field().with(action), sense).on_hover_text(label);
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled && ui.is_enabled(), label));
    let palette = Palette::of(ui.ctx());
    let p = ui.painter();
    let c = rect.center();
    let active = enabled && (response.hovered() || response.has_focus());
    if active {
        p.rect_filled(rect, 5, palette.control_hover);
    }
    let color = if !enabled {
        palette.muted.gamma_multiply(0.45)
    } else if active {
        palette.foreground
    } else {
        palette.muted
    };
    let stroke = (1.4, color);
    match action {
        Action::Close => app_design::components::paint_close_icon(p, c, color),
        Action::Previous | Action::Next => {
            let dy = if matches!(action, Action::Previous) { -6. } else { 6. };
            let tip = c + vec2(0., dy);
            p.line_segment([c - vec2(0., dy), tip], stroke);
            for x in [-5., 5.] {
                p.line_segment([tip, c + vec2(x, dy / 6.)], stroke);
            }
        }
        Action::Jump => {
            let tip = c + vec2(-6., 2.);
            p.line_segment([c + vec2(6., -5.), c + vec2(6., 2.)], stroke);
            p.line_segment([tip, c + vec2(6., 2.)], stroke);
            for y in [-4., 4.] {
                p.line_segment([tip, tip + vec2(4., y)], stroke);
            }
        }
    }
    if response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
    }
    enabled && response.clicked()
}
