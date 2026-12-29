use super::catalog::{self, Entry};
use eframe::egui::Theme;

#[derive(Clone, Copy)]
pub(in crate::ide) enum Kind {
    Root(bool),
    Folder(bool),
    File,
}

impl Kind {
    pub(super) fn fallback(self) -> usize {
        match self {
            Self::Root(true) => catalog::ROOT_OPEN,
            Self::Root(false) => catalog::ROOT,
            Self::Folder(true) => catalog::OPEN,
            Self::Folder(false) => catalog::FOLDER,
            Self::File => catalog::FILE,
        }
    }

    pub(super) fn resolve(self, name: &str, path: Option<&str>, language: Option<&str>, theme: Theme) -> usize {
        let lookup = |entries, key| lookup(entries, key, theme, self.fallback());
        let names = match self {
            Self::Root(true) => catalog::ROOTS_EXPANDED,
            Self::Root(false) => catalog::ROOTS,
            Self::Folder(true) => catalog::EXPANDED,
            Self::Folder(false) => catalog::FOLDERS,
            Self::File => catalog::FILES,
        };
        if let Some(icon) = path.and_then(|key| lookup(names, key)).or_else(|| lookup(names, name)) {
            return icon;
        }
        if matches!(self, Self::File) {
            // Try compound suffixes before shorter ones, e.g. service.dart before dart.
            for (dot, _) in name.match_indices('.') {
                if let Some(icon) = lookup(catalog::EXTENSIONS, &name[dot + 1..]) {
                    return icon;
                }
            }
            if let Some(icon) = language.and_then(|id| lookup(catalog::LANGUAGES, id)) {
                return icon;
            }
        }
        self.fallback()
    }
}

fn lookup(entries: &[Entry], key: &str, theme: Theme, fallback: usize) -> Option<usize> {
    let folded = key.to_lowercase();
    let start = entries.partition_point(|entry| entry.0 < folded.as_str());
    let mut result = None;
    for &(_, original, variants) in entries[start..].iter().take_while(|entry| entry.0 == folded) {
        let icon = usize::from(variants[usize::from(theme == Theme::Light)]);
        if original == key {
            return Some(icon);
        }
        result = Some(match result {
            Some(other) if other != icon => fallback,
            _ => icon,
        });
    }
    result
}
