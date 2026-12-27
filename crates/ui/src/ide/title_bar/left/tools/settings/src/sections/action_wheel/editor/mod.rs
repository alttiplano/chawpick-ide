use app_design::components::radial;
use app_design::theme::{Accent, Palette, fonts};
use app_i18n::{Language, Text};
use app_preferences::{FontChoice, FontWeight, Panel, SettingsCategory, Typeface, WheelAction};
use egui::{
    Align2, CursorIcon, FontId, Id, Key, Rect, Role, ScrollArea, Sense, StrokeKind, Ui, UiBuilder, WidgetInfo, vec2,
};

pub(super) const HEIGHT: f32 = 292.;
const ROW_HEIGHT: f32 = 40.;
const ROW_GAP: f32 = 4.;
const ROW_STEP: f32 = ROW_HEIGHT + ROW_GAP;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Category {
    #[default]
    Ide,
    Terminal,
    Git,
    Settings,
}

impl Category {
    const TABS: [(Category, Text); 4] = [
        (Category::Ide, Text::WheelIde),
        (Category::Terminal, Text::WheelTerminal),
        (Category::Git, Text::WheelGit),
        (Category::Settings, Text::Settings),
    ];

    fn actions(self) -> impl Iterator<Item = WheelAction> + Clone {
        WheelAction::COMMANDS
            .into_iter()
            .chain(SettingsCategory::ALL.map(WheelAction::OpenSettings))
            .filter(move |&action| Self::of(action) == self)
    }

    fn of(action: WheelAction) -> Self {
        match action {
            WheelAction::Unavailable | WheelAction::Panel(_) | WheelAction::Settings => Self::Ide,
            WheelAction::OpenSettings(_) => Self::Settings,
            WheelAction::CargoRun | WheelAction::BunDev => Self::Terminal,
            WheelAction::GitCommit | WheelAction::GitPull | WheelAction::GitPush => Self::Git,
        }
    }
}

pub(super) struct Actions {
    category: Category,
    reveal: bool,
}

impl Actions {
    pub(super) fn new(current: Option<WheelAction>) -> Self {
        Self {
            category: current.map(Category::of).unwrap_or_default(),
            reveal: true,
        }
    }

    pub(super) fn focus(&mut self, ui: &Ui, panel: Rect, current: Option<WheelAction>) {
        let mut actions = self.category.actions();
        if let Some(action) = actions.clone().find(|&a| Some(a) == current).or_else(|| actions.next()) {
            self.focus_row(ui, panel, action);
        }
    }

    fn focus_row(&mut self, ui: &Ui, panel: Rect, action: WheelAction) {
        let id = row_id(ui.scope_id(), action);
        ui.memory_mut(|m| m.request_focus(id));
        ui.scroll_to_rect(panel, None);
        self.reveal = true;
    }

    pub(super) fn navigate(
        &mut self,
        ui: &Ui,
        panel: Rect,
        current: Option<WheelAction>,
        slot: Id,
        allow_unfocused: bool,
    ) {
        let scope = ui.scope_id();
        let focused = ui.memory(|m| m.focused());
        let mut row = self.category.actions().position(|a| Some(row_id(scope, a)) == focused);
        let mut tab = Category::TABS
            .iter()
            .position(|(group, _)| Some(scope.with("wheel_categories").with(*group)) == focused);
        // Leave unrelated controls (especially text fields) in charge of their own arrows.
        if focused.map_or(!allow_unfocused, |id| id != slot && row.is_none() && tab.is_none()) {
            return;
        }
        let mut target = None;
        while let Some(key) = crate::components::take_arrow(ui) {
            let Some(index) = self.next_row(key, current, row, tab.take()) else {
                return;
            };
            row = Some(index);
            target = self.category.actions().nth(index);
        }
        if let Some(action) = target {
            self.focus_row(ui, panel, action);
        }
    }

    fn next_row(
        &mut self,
        key: Key,
        current: Option<WheelAction>,
        row: Option<usize>,
        tab: Option<usize>,
    ) -> Option<usize> {
        let forward = matches!(key, Key::ArrowRight | Key::ArrowDown);
        let step = |index: usize, len: usize| (index + if forward { 1 } else { len - 1 }) % len;
        let horizontal = matches!(key, Key::ArrowLeft | Key::ArrowRight);
        if horizontal {
            let tabs = Category::TABS;
            let index = tab
                .or_else(|| tabs.iter().position(|(c, _)| *c == self.category))
                .unwrap_or_default();
            self.category = tabs[step(index, tabs.len())].0;
        } else if let Some(index) = tab {
            self.category = Category::TABS[index].0;
        }
        let mut actions = self.category.actions();
        let count = actions.clone().count();
        if count == 0 {
            return None;
        }
        let assigned = actions.position(|a| Some(a) == current);
        let index = if horizontal {
            assigned.unwrap_or(0)
        } else {
            row.or(assigned)
                .map_or(if forward { 0 } else { count - 1 }, |i| step(i, count))
        };
        Some(index)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        current: Option<WheelAction>,
        enabled: bool,
        lang: Language,
        face: FontChoice,
    ) -> Option<Option<WheelAction>> {
        let p = Palette::of(ui.ctx());
        let painter = ui.painter();
        let bold = label_font(ui, face);
        painter.rect(
            rect,
            17,
            p.background.lerp_to_gamma(p.foreground, 0.036),
            (1., p.muted.gamma_multiply(0.24)),
            StrokeKind::Inside,
        );
        painter.text(
            rect.left_top() + vec2(16., 29.),
            Align2::LEFT_CENTER,
            lang.text(Text::WheelActions),
            FontId::new(18., bold.family.clone()),
            p.foreground,
        );
        let cleared = clear_button(ui, rect, lang, enabled && current.is_some()).then_some(None);
        let strip = Rect::from_min_size(rect.min + vec2(16., 54.), vec2(rect.width() - 32., 40.));
        let mut list = Rect::from_min_max(strip.left_bottom() + vec2(0., 8.), rect.max - vec2(16., 18.));
        self.tabs(ui, strip, list, lang, &bold);
        if matches!(self.category, Category::Terminal | Category::Git) {
            let note = painter.layout(
                lang.text(Text::WheelUnavailable).to_owned(),
                FontId::proportional(12.5),
                p.muted,
                rect.width() - 32.,
            );
            list.set_bottom(rect.bottom() - 17. - note.size().y);
            painter.galley(rect.left_bottom() + vec2(16., -13. - note.size().y), note, p.muted);
        }
        self.list(ui, list, current, enabled, lang, &bold).map(Some).or(cleared)
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        list: Rect,
        current: Option<WheelAction>,
        enabled: bool,
        lang: Language,
        bold: &FontId,
    ) -> Option<WheelAction> {
        let scope = ui.scope_id();
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("wheel_actions_list", self.category))
                .max_rect(list.with_max_x(list.right() + 8.)),
        );
        let style = &mut child.spacing_mut().scroll;
        style.floating = true;
        style.floating_width = 2.;
        style.bar_width = 7.;
        style.dormant_background_opacity = 0.10;
        style.dormant_handle_opacity = 0.45;
        let mut scroll = ScrollArea::vertical().animated(false).auto_shrink([false, false]);
        let actions = self.category.actions();
        if std::mem::take(&mut self.reveal) {
            let focused = ui.memory(|m| m.focused());
            let index = actions
                .clone()
                .position(|a| Some(row_id(scope, a)) == focused)
                .or_else(|| actions.clone().position(|a| Some(a) == current))
                .unwrap_or_default();
            let bottom = index as f32 * ROW_STEP + ROW_HEIGHT;
            scroll = scroll.vertical_scroll_offset((bottom - list.height()).max(0.));
        }
        scroll
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = ROW_GAP;
                let mut selected = None;
                for action in actions {
                    let (_, row) = ui.allocate_space(vec2(list.width(), ROW_HEIGHT));
                    let response = ui.interact(
                        row,
                        row_id(scope, action),
                        if enabled { Sense::click() } else { Sense::hover() },
                    );
                    if action_row(ui, response, action, current == Some(action), enabled, lang, bold) {
                        selected = Some(action);
                    }
                }
                selected
            })
            .inner
    }

    fn tabs(&mut self, ui: &Ui, strip: Rect, list: Rect, lang: Language, bold: &FontId) {
        let id = ui.scope_id().with("wheel_categories");
        let painter = ui.painter();
        let p = Palette::of(ui.ctx());
        let accent = Accent::of(ui.ctx());
        let body = FontId::proportional(14.);
        painter.rect_filled(strip, 11, p.background);
        let tabs = Category::TABS;
        // Keep equal tabs unless a longer translation needs more room.
        let available = strip.width() - 8.;
        let settings = painter.layout_no_wrap(lang.text(Text::Settings).into(), bold.clone(), p.foreground);
        let last_width = (available / tabs.len() as f32).max(settings.size().x + 12.);
        let width = (available - last_width) / (tabs.len() - 1) as f32;
        for (i, (group, key)) in tabs.into_iter().enumerate() {
            let w = if group == Category::Settings { last_width } else { width };
            let tab = Rect::from_min_size(strip.min + vec2(4. + width * i as f32, 4.), vec2(w, 32.));
            let response = ui.interact(tab, id.with(group), Sense::click());
            let active = group == self.category;
            let label = lang.text(key);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
            if active {
                painter.rect_filled(tab, 8, ui.visuals().selection.bg_fill);
            } else if response.hovered() {
                painter.rect_filled(tab, 8, p.control_hover);
            }
            if response.gained_focus() {
                // The inner list can only scroll its own rows when the layout is stacked.
                ui.scroll_to_rect(strip.union(list), None);
            }
            if response.has_focus() {
                painter.rect_stroke(tab, 8, (1., accent), StrokeKind::Inside);
            }
            painter.text(
                tab.center(),
                Align2::CENTER_CENTER,
                label,
                if active { bold.clone() } else { body.clone() },
                if active { p.foreground } else { p.muted },
            );
            if !active && response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.category = group;
                self.reveal = true;
                ui.ctx().request_repaint();
            }
        }
    }
}

fn clear_button(ui: &Ui, rect: Rect, lang: Language, enabled: bool) -> bool {
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let painter = ui.painter();
    let id = ui.scope_id().with("wheel_actions");
    let label = lang.text(Text::ClearSlot);
    let clear_text = painter.layout_no_wrap(label.to_owned(), FontId::proportional(14.), p.foreground);
    // Match the inset of Reset in the wheel selector above.
    let clear_right = rect.right() - 19.;
    let clear_rect = Rect::from_min_max(
        egui::pos2(clear_right - clear_text.size().x - 8., rect.top() + 14.),
        egui::pos2(clear_right + 8., rect.top() + 44.),
    );
    let clear = ui.interact(
        clear_rect,
        id.with("clear"),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    clear.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if clear.gained_focus() {
        clear.scroll_to_me(None);
    }
    if clear.has_focus() {
        painter.rect_stroke(clear_rect, 6, (1., accent), StrokeKind::Inside);
    }
    let ink = if !enabled {
        p.muted
    } else if clear.has_focus() || clear.hovered() {
        p.foreground
    } else {
        accent
    };
    let clear_pos = egui::pos2(
        clear_right - clear_text.size().x,
        clear_rect.center().y - clear_text.size().y / 2.,
    );
    painter.galley_with_override_text_color(clear_pos, clear_text, ink);
    enabled && clear.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn row_id(scope: Id, action: WheelAction) -> Id {
    scope.with(("wheel_action", description(action) as u32))
}

fn action_row(
    ui: &Ui,
    response: egui::Response,
    action: WheelAction,
    active: bool,
    enabled: bool,
    lang: Language,
    bold: &FontId,
) -> bool {
    let painter = ui.painter();
    let p = Palette::of(ui.ctx());
    let accent = Accent::of(ui.ctx());
    let row = response.rect;
    let label = action.label(lang);
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, active, label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(row) {
        return false;
    }
    if enabled && response.clicked_by(egui::PointerButton::Primary) {
        response.request_focus();
    }
    let focused = enabled && response.has_focus();
    if active {
        painter.rect_filled(row, 9, p.background.lerp_to_gamma(accent, 0.16));
    } else if focused {
        painter.rect_filled(row, 9, p.control_pressed);
    } else if enabled && response.hovered() {
        painter.rect_filled(row, 9, p.control_hover);
    }
    if focused {
        let marker = Rect::from_center_size(row.left_center() + vec2(2.5, 0.), vec2(3., 18.));
        painter.rect_filled(marker, 2, accent);
    }
    radial::paint_action_icon(
        painter,
        row.left_center() + vec2(17., 0.),
        action,
        if active {
            accent
        } else if enabled {
            p.foreground
        } else {
            p.muted
        },
        17.,
    );
    let split = row.left()
        + if matches!(action, WheelAction::OpenSettings(_)) {
            (row.width() * 0.47).min(198.)
        } else {
            (row.width() * 0.39).clamp(138., 158.)
        };
    let name = painter.layout(
        label.to_owned(),
        bold.clone(),
        if enabled { p.foreground } else { p.muted },
        split - row.left() - 42.,
    );
    painter.galley(row.left_center() + vec2(34., -name.size().y / 2.), name, p.foreground);
    let detail = painter.layout(
        lang.text(description(action)).to_owned(),
        FontId::proportional(13.5),
        p.muted,
        row.right() - split - 28.,
    );
    painter.galley(
        egui::pos2(split, row.center().y - detail.size().y / 2.),
        detail,
        p.muted,
    );
    if active {
        let at = row.right_center() - vec2(15., 0.);
        painter.add(egui::Shape::line(
            vec![at + vec2(-6., 0.), at + vec2(-2., 4.), at + vec2(6., -5.)],
            (1.8, accent),
        ));
    }

    enabled && !active && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn label_font(ui: &Ui, face: FontChoice) -> FontId {
    let family = match face.family {
        Typeface::Default => Typeface::Geist,
        Typeface::Monospace => Typeface::JetBrainsMono,
        other => other,
    };
    let font = fonts::preview(FontChoice {
        family,
        weight: FontWeight::SemiBold,
        size: 14,
    });
    if ui.fonts(|fonts| fonts.definitions().families.contains_key(&font.family)) {
        font
    } else {
        FontId::proportional(14.)
    }
}

fn description(action: WheelAction) -> Text {
    match action {
        WheelAction::Panel(Panel::Left) => Text::WheelLeftHint,
        WheelAction::Panel(Panel::Right) => Text::WheelRightHint,
        WheelAction::Panel(Panel::Bottom) => Text::WheelBottomHint,
        WheelAction::Unavailable => Text::ActionUnavailable,
        WheelAction::Settings => Text::WheelSettingsHint,
        WheelAction::OpenSettings(category) => match category {
            SettingsCategory::Keys => Text::WheelKeysHint,
            SettingsCategory::Appearance => Text::WheelAppearanceHint,
            SettingsCategory::Wheel => Text::WheelEditHint,
            SettingsCategory::Audio => Text::WheelAudioHint,
            SettingsCategory::Chat => Text::WheelChatHint,
            SettingsCategory::Pet => Text::WheelPetHint,
            SettingsCategory::General => Text::WheelGeneralHint,
            SettingsCategory::Account => Text::WheelAccountHint,
        },
        WheelAction::CargoRun => Text::WheelCargoHint,
        WheelAction::BunDev => Text::WheelBunHint,
        WheelAction::GitCommit => Text::WheelCommitHint,
        WheelAction::GitPull => Text::WheelPullHint,
        WheelAction::GitPush => Text::WheelPushHint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_window::test_support::Window;
    use egui::{Shape, Theme, pos2};

    #[test]
    fn each_category_reveals_an_assigned_action_beyond_the_visible_rows() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        let list = Rect::from_min_size(pos2(30., 30.), vec2(400., ROW_HEIGHT));
        for category in [Category::Ide, Category::Terminal, Category::Git, Category::Settings] {
            let last = category.actions().last().unwrap();
            let mut actions = Actions::new(Some(last));
            let widgets = window.frame(vec![], |ui| {
                actions.list(
                    ui,
                    list,
                    Some(last),
                    true,
                    Language::English,
                    &FontId::proportional(14.),
                );
            });
            let row = app_window::test_support::find(&widgets, last.label(Language::English)).rect;
            assert!((row.top() - list.top()).abs() < 1., "{category:?}: {row:?}");
        }
    }

    #[test]
    fn labels_and_descriptions_fit_their_rows_in_all_languages() {
        let window = Window::new(app_window::INITIAL_SIZE, 1., 1.);
        window.run(vec![], |ui| fonts::install(ui.ctx(), Default::default()));

        for theme in [Theme::Dark, Theme::Light] {
            window.set_theme(theme);
            for &family in Typeface::INTERFACE {
                let face = FontChoice {
                    family,
                    ..FontChoice::INTERFACE
                };
                for lang in Language::ALL {
                    for width in [364., 440., 482.] {
                        let panel = Rect::from_min_size(pos2(18., 18.), vec2(width, HEIGHT));
                        for current in [
                            WheelAction::Settings,
                            WheelAction::CargoRun,
                            WheelAction::GitCommit,
                            WheelAction::OpenSettings(SettingsCategory::Appearance),
                            WheelAction::OpenSettings(SettingsCategory::Account),
                        ] {
                            let mut actions = Actions::new(Some(current));
                            let output = window.run(vec![], |ui| {
                                actions.show(ui, panel, Some(current), true, lang, face);
                            });
                            let labels: Vec<_> = output
                                .shapes
                                .iter()
                                .filter_map(|item| {
                                    if let Shape::Text(t) = &item.shape {
                                        Some((t.galley.text(), Rect::from_min_size(t.pos, t.galley.size())))
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            for (i, (text, rect)) in labels.iter().enumerate() {
                                assert!(
                                    panel.contains_rect(*rect),
                                    "{family:?} {lang:?} {width} {text} {rect:?}"
                                );
                                for (other, bounds) in &labels[..i] {
                                    assert!(
                                        !rect.intersects(*bounds),
                                        "{family:?} {lang:?} {width} {text} {rect:?} overlaps {other} {bounds:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
