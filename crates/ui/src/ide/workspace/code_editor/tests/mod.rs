mod editing;
mod navigation;
mod rendering;
mod search;
mod themes;

use super::*;
use crate::test_support::{Output, Window, find, press, project_tempdir};
use app_window::test_support::{PRIMARY_MODIFIER, pointer};
use std::time::Duration;

fn ink(output: &Output) -> impl Iterator<Item = (&str, egui::Pos2)> {
    output.shapes.iter().filter_map(|item| {
        if let egui::Shape::Text(text) = &item.shape {
            Some((text.galley.text(), text.pos))
        } else {
            None
        }
    })
}

fn session(text: &str) -> app_editor::Session<()> {
    let mut session = app_editor::Session::default();
    session.open(
        "sample".into(),
        app_editor::Buffer::build([text], false, || false).unwrap(),
        (),
    );
    session
}

fn modified(key: Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    let mut events = press(key);
    if let egui::Event::Key { modifiers: m, .. } = &mut events[0] {
        *m = modifiers;
    }
    events
}
