use super::*;
use screen::Emulator;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn workspace_and_hidden_panels_are_lazy() {
    let wakes = Arc::new(AtomicUsize::new(0));
    let count = wakes.clone();
    let mut sessions = Sessions::new(&app_tasks::Executor::default(), move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(
        sessions.open(Target::Shell, Program::default(), Size::default()),
        Err(Error::Directory)
    );
    let generation = sessions.generation;
    sessions.reset();
    assert_ne!(sessions.generation, generation);
    assert!(sessions.sessions.is_empty());
    assert_eq!(wakes.load(Ordering::Relaxed), 0);
}

#[test]
fn dimensions_must_fit_the_pty_and_the_screen_budget() {
    for (columns, rows, width) in [(0, 40, 8), (80, 0, 8), (512, 256, 8), (120, 40, u16::MAX)] {
        assert_eq!(
            Size {
                columns,
                rows,
                cell_width: width,
                ..Default::default()
            }
            .validate(),
            Err(Error::Size)
        );
    }
}

#[test]
fn fragmented_vt_and_unicode_preserve_styles_spacers_and_unchanged_rows() {
    let mut vt = Emulator::new(Size::default()).unwrap();
    let mut replies = Vec::new();
    for b in "\x1b[31m界e\u{301}🙂\x1b[0m".as_bytes() {
        vt.feed(&[*b], &mut replies).unwrap();
    }
    let first = vt.screen().unwrap();
    assert_eq!(first.cursor, Some((5, 0)));
    assert_eq!(first.rows[0][0].foreground, Color::Indexed(1));
    assert_eq!(first.rows[0][0].width, 2);
    assert_eq!(first.rows[0][1].width, 0);
    assert_eq!(first.rows[0][2].text, "e\u{301}");
    vt.feed(b"z\x1b[6n", &mut replies).unwrap();
    assert_eq!(replies, b"\x1b[1;7R");
    let second = vt.screen().unwrap();
    assert_eq!(second.rows[0][5].text, "z");
    assert!(Arc::ptr_eq(&first.rows[2], &second.rows[2]));
    assert!(!Arc::ptr_eq(&first.rows[0], &second.rows[0]));
}

#[test]
fn alternate_buffer_and_scroll_are_reversible() {
    let mut vt = Emulator::new(Size {
        rows: 3,
        ..Size::default()
    })
    .unwrap();
    let mut replies = Vec::new();
    vt.feed(b"a\r\nb\r\nc\r\nd", &mut replies).unwrap();
    assert_eq!(vt.screen().unwrap().history_rows, 1);
    vt.scroll(-1);
    assert_eq!(vt.screen().unwrap().rows[0][0].text, "a");
    vt.scroll(1);
    assert_eq!(vt.screen().unwrap().rows[0][0].text, "b");
    vt.feed(b"\x1b[?1049h\x1b[?2004h\x1b[Halt", &mut replies).unwrap();
    let screen = vt.screen().unwrap();
    assert!(screen.alternate && screen.bracketed_paste);
    vt.feed(b"\x1b[?1049l", &mut replies).unwrap();
    let screen = vt.screen().unwrap();
    assert!(!screen.alternate);
    assert_eq!(screen.rows[2][0].text, "d");
}
