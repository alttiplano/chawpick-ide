mod layout;
mod style;

use crate::{Action, View, content::Content, sidebar::Sidebar};

use app_design::{components::BarButton, theme::Palette};
use app_i18n::{Language, Text};
use app_preferences::SettingsCategory;
use egui::{Align2, Context, Frame, Id, Modal, Rect, Ui};

pub struct Settings {
    opener: Id,
    closing: bool,
    nav: Sidebar,
    content: Content,
}

impl Settings {
    pub fn open(ctx: &Context, opener: Id) -> Self {
        Self::open_at(ctx, opener, SettingsCategory::default())
    }

    pub fn open_at(ctx: &Context, opener: Id, category: SettingsCategory) -> Self {
        crate::sections::general::prepare_language_font(ctx);
        Self {
            opener,
            closing: false,
            nav: Sidebar::new(category),
            content: Content::default(),
        }
    }

    pub fn allows_start_menu(&self, ctx: &Context) -> bool {
        !self.content.keys.recorder.is_recording()
            && !self.content.chat.is_recording()
            && ctx.memory(|m| {
                m.top_modal_layer()
                    .is_none_or(|layer| layer.id == self.opener.with("settings_modal"))
            })
    }

    pub fn take_action(&mut self) -> Option<Action> {
        self.content.action.take()
    }

    /// Draw while open. Returns true when the owner should dismiss the dialog.
    pub fn show(&mut self, ctx: &Context, mut view: View<'_>) -> bool {
        let language = view.language;
        // egui blocks the opener until the pass after the modal was last drawn.
        if self.closing {
            ctx.memory_mut(|memory| memory.request_focus(self.opener));
            ctx.request_repaint();
            return true;
        }
        self.content.keys.recorder.listen(ctx, view.store);
        self.content.chat.listen(ctx);
        let id = self.opener.with("settings_modal");
        let theme = ctx.theme();
        let viewport = ctx.content_rect().size();
        let size = layout::size(viewport);
        // Center with this pass's dimensions, even while egui still remembers the previous size.
        let area = Modal::default_area(id)
            .anchor(Align2::LEFT_TOP, (viewport - size) * 0.5)
            .constrain(false)
            .default_size(size)
            .fade_in(false)
            .accessible_name(language.text(Text::Settings));
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(style::backdrop(theme))
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                app_design::theme::fonts::apply_sizes(ui, view.store.preferences().typography);
                let palette = Palette::of(ui.ctx());
                let accent = app_design::theme::Accent::of(ui.ctx());
                let visuals = ui.visuals_mut();
                visuals.weak_text_color = Some(palette.muted);
                visuals.selection.bg_fill = palette.background.lerp_to_gamma(accent, 0.27);
                visuals.selection.stroke.color = palette.foreground;
                ui.spacing_mut().interact_size.y = 24.;
                let scroll = &mut ui.spacing_mut().scroll;
                scroll.floating_width = 2.;
                scroll.dormant_handle_opacity = 0.32;
                let bounds = ui.min_rect();
                style::paint_panels(ui.painter(), bounds, layout::sidebar(bounds), theme);
                let sidebar = layout::sidebar(bounds);
                let close = layout::close_button(bounds);
                let close_id = ui.scope_id().with("close");
                // Follow Tab and pointer clicks, but never switch panes just because the pointer moved.
                if !egui::Popup::is_any_open(ctx) && self.allows_start_menu(ctx) {
                    let focused = ui.memory(|m| m.focused());
                    let in_pane = |id: Id| {
                        ctx.read_response(id)
                            .filter(|widget| widget.layer_id == ui.layer_id())
                            .map(|widget| id != close_id && widget.rect.center().x > sidebar.right())
                    };
                    if let Some(pos) =
                        ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten())
                    {
                        if bounds.contains(pos) && !close.contains(pos) {
                            let target = !sidebar.contains(pos);
                            self.nav.in_content = target;
                            if let Some(id) = focused
                                && in_pane(id).is_some_and(|current| current != target)
                            {
                                ui.memory_mut(|m| m.surrender_focus(id));
                            }
                        }
                    } else if let Some(id) = focused
                        && id != self.opener
                        && let Some(content) = in_pane(id)
                    {
                        self.nav.in_content = content;
                    }
                }
                let padding = if sidebar.width() < 240. { 9. } else { 18. };
                let mut left = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("sidebar")
                        .max_rect(sidebar.shrink2(egui::vec2(padding, 7.))),
                );
                let jump = self.nav.show(&mut left, sidebar, language, view.motion);
                if jump.is_some() {
                    self.content.keys.recorder.cancel();
                    self.content.chat.cancel();
                }
                let mut right = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("content")
                        .max_rect(bounds.with_min_x(sidebar.right() + 1.)),
                );
                self.content.show(&mut right, &mut self.nav, jump, &mut view);
                self.close_button(ui, close, language)
            });
        // Give recorders, fields, confirmation prompts and popups first refusal.
        if self.nav.in_content
            && modal.is_top_modal
            && !modal.any_popup_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.nav.return_to_sidebar(ctx);
            ctx.request_repaint();
        }
        self.closing = modal.inner || modal.should_close();
        if self.closing {
            ctx.request_repaint();
        }
        false
    }

    fn close_button(&self, ui: &mut Ui, rect: Rect, language: Language) -> bool {
        let id = ui.scope_id().with("close");
        let (close, color) = BarButton::Standard.show(ui, rect, id, language.text(Text::Close), Palette::of(ui.ctx()));
        if ui.memory(|memory| memory.has_focus(self.opener)) {
            close.request_focus();
        }
        if let Some(color) = color {
            crate::components::paint_close_icon(ui.painter(), rect.center(), color);
        }
        close.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

#[cfg(test)]
mod tests;
