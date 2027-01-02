mod action_wheel;
mod connectivity;
mod git;
mod panels;
mod shortcuts;
mod workspace;
mod zen;

use super::*;
use crate::test_support::{Window, find, project_tempdir};
use egui::{Event, Key, Modifiers, PointerButton, Theme};

pub(super) fn active_project() -> (tempfile::TempDir, app_project::Session) {
    let dir = project_tempdir();
    let root = dir.path().join("example");
    std::fs::create_dir(&root).unwrap();
    let mut project = app_project::Session::default();
    let (send, ready) = std::sync::mpsc::channel();
    project.open(&[root], move || send.send(()).unwrap());
    ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    project.poll();
    (dir, project)
}

pub(super) fn alt_press(key: Key) -> Vec<Event> {
    vec![
        Event::ModifiersChanged(Modifiers::ALT),
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            physical_key: None,
            modifiers: Modifiers::ALT,
        },
    ]
}
