use app_account::Session;
use app_design::{motion::MotionPreference, theme::Palette};
use app_i18n::{Language, Text};
use eframe::egui::{self, Key, Response, Sense, Stroke, Ui, pos2, vec2};

use super::Avatar;
use crate::ide::Clicked;
use crate::ide::title_bar::surface;

const WIDTH: f32 = 224.0;
const INSET: i8 = 8;
const TIP: f32 = 7.0;

struct Account<'a> {
    username: &'a str,
    provider: Option<&'a str>,
    profile_url: &'a str,
}

impl Avatar {
    pub(in crate::ide::title_bar) fn menu(
        &mut self,
        ui: &Ui,
        trigger: &Response,
        session: &Session,
        language: Language,
        motion: MotionPreference,
        blocked: bool,
    ) -> Option<Clicked> {
        let account = Account {
            username: session.username(),
            provider: session.login_provider(),
            profile_url: session.profile_url(),
        };
        self.panel(ui, trigger, account, language, motion, blocked)
    }

    fn panel(
        &mut self,
        ui: &Ui,
        trigger: &Response,
        account: Account<'_>,
        language: Language,
        motion: MotionPreference,
        blocked: bool,
    ) -> Option<Clicked> {
        let ctx = ui.ctx();
        let id = trigger.id.with("account_menu");
        if blocked || !app_window::frame::is_visible(ui) {
            self.open = false;
            self.fading = false;
            ctx.animate_bool_with_time(id, false, 0.);
            return None;
        }
        if self.open && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.open = false;
            trigger.request_focus();
        }
        let duration = if motion == MotionPreference::Normal { 0.12 } else { 0. };
        let opacity = ctx.animate_bool_with_time(id, self.open, duration);
        self.fading = !self.open && opacity > 0.;
        if !self.is_open() {
            return None;
        }
        let anchor = trigger.rect.center_bottom();
        let width = WIDTH.min((ctx.content_rect().width() - 24.).max(1.));
        let x = (anchor.x - width / 2.)
            .min(ctx.content_rect().right() - width - 8.)
            .max(ctx.content_rect().left() + 8.);
        let palette = Palette::of(ctx);
        let panel = egui::Area::new(id)
            .fixed_pos(pos2(x, anchor.y + TIP + 4.))
            .default_width(width)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .enabled(self.open)
            .interactable(self.open)
            .sense(Sense::hover())
            .show(ctx, |ui| {
                ui.set_opacity(opacity);
                let border = Stroke::new(1., palette.muted.gamma_multiply(0.5));
                let frame = egui::Frame::popup(ui.style())
                    .fill(palette.background)
                    .corner_radius(9)
                    .stroke(border)
                    .inner_margin(INSET);
                let result = frame.show(ui, |ui| {
                    ui.set_width((width - frame.total_margin().sum().x).max(1.));
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        ui.add_space(6.);
                        header(ui, language, account.username, account.provider);
                    });
                    ui.add_space(3.);
                    ui.separator();
                    let profile = row(ui, language, Text::ViewProfile);
                    let logout = row(ui, language, Text::SignOut);
                    if self.open && trigger.has_focus() {
                        profile.request_focus();
                    } else if self.open && ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp)) {
                        if profile.has_focus() {
                            logout.request_focus();
                        } else {
                            profile.request_focus();
                        }
                    }
                    (profile.clicked(), logout.clicked())
                });
                let top = result.response.rect.top();
                let points = vec![
                    pos2(anchor.x - TIP, top + 1.),
                    pos2(anchor.x, top - TIP),
                    pos2(anchor.x + TIP, top + 1.),
                ];
                ui.painter().add(egui::Shape::convex_polygon(
                    points.clone(),
                    palette.background,
                    Stroke::NONE,
                ));
                ui.painter().add(egui::Shape::line(points, border));
                result.inner
            });
        if !self.open {
            return None;
        }
        let (view, sign_out) = panel.inner;
        if view || sign_out {
            ctx.request_repaint();
            self.open = false;
            trigger.request_focus();
            if sign_out {
                return Some(Clicked::SignOut);
            }
            ctx.open_url(egui::OpenUrl::new_tab(account.profile_url));
        } else if !trigger.clicked() && panel.response.clicked_elsewhere() {
            self.open = false;
            ctx.request_repaint();
        }
        None
    }
}

fn header(ui: &mut Ui, language: Language, username: &str, provider: Option<&str>) {
    let provider = match provider {
        Some("google") => Some("Google"),
        Some("github") => Some("GitHub"),
        Some("email") => Some(language.text(Text::LoginEmail)),
        _ => None,
    };
    let mut job = egui::text::LayoutJob::default();
    let palette = Palette::of(ui.ctx());
    let font = egui::TextStyle::Button.resolve(ui.style());
    job.append(
        &format!("@{username}"),
        0.,
        egui::TextFormat::simple(font.clone(), palette.foreground),
    );
    if let Some(provider) = provider {
        job.append(
            &format!(" ({provider})"),
            0.,
            egui::TextFormat::simple(font, palette.muted),
        );
    }
    ui.add(egui::Label::new(job).truncate());
}

fn row(ui: &mut Ui, language: Language, action: Text) -> Response {
    let label = language.text(action);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let palette = Palette::of(ui.ctx());
    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 5., palette.control_hover);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            5.,
            (1.5, surface::accent(ui.ctx().theme())),
            egui::StrokeKind::Inside,
        );
    }
    let center = rect.left_center() + vec2(17., 0.);
    let stroke = Stroke::new(1.4, palette.foreground);
    let at = |x, y| center + vec2(x, y);
    if action == Text::ViewProfile {
        painter.circle_stroke(at(0., -3.5), 3., stroke);
        painter.add(egui::Shape::line(
            vec![
                at(-5.5, 6.),
                at(-5.5, 4.),
                at(-3., 2.),
                at(3., 2.),
                at(5.5, 4.),
                at(5.5, 6.),
            ],
            stroke,
        ));
    } else {
        painter.add(egui::Shape::line(
            vec![at(-1., -6.), at(-6., -6.), at(-6., 6.), at(-1., 6.)],
            stroke,
        ));
        painter.line_segment([at(-2., 0.), at(7., 0.)], stroke);
        painter.add(egui::Shape::line(vec![at(3., -4.), at(7., 0.), at(3., 4.)], stroke));
    }
    painter.text(
        at(17., 0.),
        egui::Align2::LEFT_CENTER,
        label,
        egui::TextStyle::Button.resolve(ui.style()),
        palette.foreground,
    );
    response
}

#[cfg(test)]
mod tests;
