mod cli_updates;
pub(crate) use cli_updates::CliAction;
mod code;
mod sidebar;
mod zen;

use app_i18n::{Language, Text};
pub(crate) use code::{AgentAction, Code};
use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(super) struct AgentsPanel {
    root: Option<PathBuf>,
    threads: Threads,
    inactive: HashMap<Option<PathBuf>, Threads>,
}

struct Threads {
    scope: u64,
    count: usize,
    active: usize,
}

impl Default for Threads {
    fn default() -> Self {
        // A fresh scope prevents egui from reusing sidebar focus across profiles.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            scope: NEXT.fetch_add(1, Ordering::Relaxed),
            count: 1,
            active: 1,
        }
    }
}

impl Threads {
    fn create(&mut self) {
        self.count += 1;
        self.active = self.count;
    }
}

impl AgentsPanel {
    pub(super) fn track_project(&mut self, root: Option<&Path>) {
        if self.root.as_deref() != root {
            let previous = std::mem::replace(&mut self.root, root.map(Path::to_owned));
            let threads = self.inactive.remove(&self.root).unwrap_or_default();
            self.inactive
                .insert(previous, std::mem::replace(&mut self.threads, threads));
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui, language: Language) {
        ui.push_id(self.threads.scope, |ui| sidebar::show(ui, language, &mut self.threads));
    }

    pub(super) fn show_zen(&self, ui: &mut egui::Ui, language: Language) {
        zen::show(ui, language, self.threads.active);
    }
}

fn thread_title(language: Language, number: usize) -> String {
    language.text_with(Text::ZenThread, &[("number", &number.to_string())])
}
