use app_git::{Repository, remotes::Addition};
use app_i18n::{Language, Text};
use eframe::egui::{self, Ui};

pub(super) enum Action {
    Reuse(String),
    Save(Addition),
}

pub(super) struct Form {
    review: Option<Addition>,
    invalid: bool,
    repository: Repository,
    names: Vec<String>,
    name: String,
    url: String,
}

impl Form {
    pub fn new(repository: Repository, names: Vec<String>) -> Self {
        let name = if names.iter().any(|n| n == "origin") {
            String::new()
        } else {
            "origin".into()
        };
        Self {
            review: None,
            invalid: false,
            repository,
            names,
            name,
            url: String::new(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, lang: Language) -> Option<Action> {
        ui.heading(lang.text(Text::GitAddRemote));
        ui.monospace(self.repository.root.to_string_lossy());
        if self.review.is_some() {
            ui.label(lang.text(Text::GitRemoteName));
            ui.monospace(&self.name);
            ui.label(lang.text(Text::GitDestination));
            ui.monospace(&self.url);
            ui.label(lang.text(Text::GitRemoteLocal));
            if super::confirm_button(ui, lang.text(Text::GitAddRemote)) {
                return self.review.take().map(Action::Save);
            }
            if ui.button(lang.text(Text::Back)).clicked() {
                self.review = None;
            }
            return None;
        }
        if !self.names.is_empty() {
            let mut reuse = None;
            egui::ComboBox::from_id_salt("reuse-remote")
                .selected_text(lang.text(Text::GitUseRemote))
                .show_ui(ui, |ui| {
                    for name in &self.names {
                        if ui.selectable_label(false, name).clicked() {
                            reuse = Some(name.clone());
                        }
                    }
                });
            if reuse.is_some() {
                return reuse.map(Action::Reuse);
            }
        }
        ui.label(lang.text(Text::GitRemoteName));
        if ui.text_edit_singleline(&mut self.name).changed() {
            self.invalid = false;
        }
        if self.names.contains(&self.name) {
            ui.label(lang.text(Text::GitRemoteTaken));
        }
        ui.label(lang.text(Text::GitRemoteUrl));
        let mut edit = egui::TextEdit::singleline(&mut self.url).password(true).show(ui);
        edit.state.clear_undoer();
        edit.state.store(ui.ctx(), edit.response.id);
        if edit.response.changed() {
            self.invalid = false;
        }
        if self.invalid {
            ui.label(lang.text(Text::GitRemoteInvalid));
        }
        let ready = !self.name.is_empty() && !self.url.is_empty() && !self.names.contains(&self.name);
        let review = ui.add_enabled(ready, egui::Button::new(lang.text(Text::GitReview)));
        if review.clicked() {
            if review.clicked_by(egui::PointerButton::Primary) {
                review.surrender_focus();
            }
            self.review = Addition::new(&self.repository, &self.name, &self.url);
            self.invalid = self.review.is_none();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::components::branch_picker::tests::snapshot;

    #[test]
    fn origin_is_only_suggested_when_free() {
        let repo = snapshot().repository;
        let free = Form::new(repo.clone(), vec!["team".into()]);
        assert_eq!(free.name, "origin");
        let taken = Form::new(repo, vec!["team".into(), "origin".into()]);
        assert!(taken.name.is_empty());
        assert_eq!(taken.names, ["team", "origin"]);
    }

    #[test]
    fn review_requires_a_separate_confirmation() {
        use crate::test_support::{Window, find};
        use app_window::test_support::pointer;
        let window = Window::new(app_window::MIN_SIZE, 1., 1.);
        let lang = Language::English;
        let mut form = Form::new(snapshot().repository, vec![]);
        form.url = "git@code.example:group/project.git".into();
        let mut saved = 0;
        let mut draw = |events| {
            window.frame(events, |ui| {
                if let Some(Action::Save(_)) = form.show(ui, lang) {
                    saved += 1;
                }
            })
        };
        for label in [Text::GitReview, Text::Back, Text::GitReview, Text::GitAddRemote] {
            let widgets = draw(vec![]);
            if label == Text::GitAddRemote {
                find(&widgets, "origin");
                find(&widgets, "git@code.example:group/project.git");
            }
            let pos = widgets
                .iter()
                .find(|w| w.role == egui::Role::Button && w.text == lang.text(label))
                .unwrap()
                .rect
                .center();
            for down in [true, false] {
                draw(pointer(pos, Some(down)));
            }
        }
        assert_eq!(saved, 1);
    }
}
