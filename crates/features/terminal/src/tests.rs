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
    let mut replies = std::collections::VecDeque::new();
    for b in "\x1b[31m界e\u{301}🙂\x1b[0m".as_bytes() {
        vt.feed(&[*b], Some(&mut replies)).unwrap();
    }
    let first = vt.screen().unwrap();
    assert_eq!(first.cursor, Some((5, 0)));
    assert_eq!(first.rows[0][0].foreground, Color::Indexed(1));
    assert_eq!(first.rows[0][0].width, 2);
    assert_eq!(first.rows[0][1].width, 0);
    assert_eq!(first.rows[0][2].text, "e\u{301}");
    vt.feed(b"z\x1b[6n", Some(&mut replies)).unwrap();
    assert_eq!(replies.make_contiguous(), b"\x1b[1;7R");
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
    vt.feed(b"a\r\nb\r\nc\r\nd", None).unwrap();
    assert_eq!(vt.screen().unwrap().history_rows, 1);
    vt.scroll(-1);
    assert_eq!(vt.screen().unwrap().rows[0][0].text, "a");
    vt.scroll(1);
    assert_eq!(vt.screen().unwrap().rows[0][0].text, "b");
    vt.feed(b"\x1b[?1049h\x1b[?2004h\x1b[Halt", None).unwrap();
    let screen = vt.screen().unwrap();
    assert!(screen.alternate && screen.bracketed_paste);
    vt.feed(b"\x1b[?1049l", None).unwrap();
    let screen = vt.screen().unwrap();
    assert!(!screen.alternate);
    assert_eq!(screen.rows[2][0].text, "d");
}

#[test]
fn long_grapheme_lines_keep_soft_wraps_across_resize_and_alternate_screen() {
    let mut vt = Emulator::new(Size {
        columns: 10,
        rows: 8,
        ..Default::default()
    })
    .unwrap();
    let data = "界e\u{301}🙂".repeat(6);
    vt.feed(data.as_bytes(), None).unwrap();
    let first = vt.screen().unwrap();
    assert!(first.wrapped[0] && first.wrapped[1] && !first.wrapped[2]);
    vt.resize(Size {
        columns: 15,
        rows: 8,
        ..Default::default()
    })
    .unwrap();
    vt.feed(b"\x1b[?1049h\x1b[Halt", None).unwrap();
    assert!(vt.screen().unwrap().alternate);
    vt.feed(b"\x1b[?1049l", None).unwrap();
    let screen = vt.screen().unwrap();
    assert!(!screen.alternate);
    assert!(screen.wrapped[0] && !screen.wrapped[1]);
    let text: String = screen
        .rows
        .iter()
        .flat_map(|r| r.iter().map(|c| c.text.as_str()))
        .collect();
    assert_eq!(text.trim_end(), data);
}

#[test]
fn negotiated_input_uses_worker_modes_for_keys_focus_and_mouse() {
    let mut vt = Emulator::new(Size::default()).unwrap();
    let key = |key, ctrl, shift| Input::Key {
        key,
        action: KeyAction::Press,
        text: None,
        modifiers: Modifiers {
            ctrl,
            shift,
            ..Default::default()
        },
    };
    let arrow = key(Key::ArrowLeft, false, false);
    let enter = key(Key::Enter, false, true);
    let mouse = |action| Input::Mouse {
        action,
        x: 12,
        y: 39,
        modifiers: Default::default(),
    };
    let press = mouse(MouseAction::Press(MouseButton::Left));
    assert_eq!(vt.encode(arrow).unwrap(), b"\x1b[D");
    assert_eq!(vt.encode(key(Key::Tab, false, false)).unwrap(), b"\t");
    assert_eq!(vt.encode(key(Key::Escape, false, false)).unwrap(), b"\x1b");
    assert_eq!(vt.encode(key(Key::Character('c'), true, false)).unwrap(), b"\x03");
    assert_eq!(vt.encode(key(Key::Character('x'), true, false)).unwrap(), b"\x18");
    assert_eq!(vt.encode(enter).unwrap(), b"\x1b[27;2;13~");
    assert!(vt.encode(Input::Focus(true)).unwrap().is_empty());
    assert!(vt.encode(press).unwrap().is_empty());
    vt.feed(b"\x1b[?1h\x1b[?1004h\x1b[?1000h\x1b[?1006h", None).unwrap();
    assert!(vt.screen().unwrap().mouse_tracking);
    assert_eq!(vt.encode(arrow).unwrap(), b"\x1bOD");
    assert_eq!(vt.encode(Input::Focus(true)).unwrap(), b"\x1b[I");
    assert_eq!(vt.encode(Input::Focus(false)).unwrap(), b"\x1b[O");
    assert_eq!(vt.encode(press).unwrap(), b"\x1b[<0;2;3M");
    assert_eq!(
        vt.encode(mouse(MouseAction::Release(MouseButton::Left))).unwrap(),
        b"\x1b[<0;2;3m"
    );
    assert_eq!(
        vt.encode(mouse(MouseAction::Press(MouseButton::WheelUp))).unwrap(),
        b"\x1b[<64;2;3M"
    );
    vt.feed(b"\x1b[>1u", None).unwrap();
    assert_eq!(vt.encode(enter).unwrap(), b"\x1b[13;2u");
}

#[test]
fn clipboard_payloads_cannot_escape_brackets_or_submit_lines_in_plain_mode() {
    for data in [
        "",
        "a\0b",
        "a\x08b",
        "a\x7fb",
        "a\u{9b}201~b",
        "a\x1b[201~b",
        "\x1b]52;c;?\x07",
    ] {
        assert!(Paste::new(data).is_none());
    }
    assert!(Paste::new(&"x".repeat(16 * 1024 + 1)).is_none());
    let mut vt = Emulator::new(Size::default()).unwrap();
    let multi = Paste::new("a\r\nb\rc\nd\u{2028}e\u{2029}\tf\n").unwrap();
    assert!(multi.multiline());
    assert_eq!(vt.paste(multi.clone()).unwrap(), b"a b c d e  f ");
    vt.feed(b"\x1b[?2004h", None).unwrap();
    assert_eq!(
        vt.paste(multi.clone()).unwrap(),
        b"\x1b[200~a\nb\nc\nd\ne\n f\n\x1b[201~"
    );
    let single = Paste::new("界").unwrap();
    assert!(!single.multiline());
    assert_eq!(vt.paste(single).unwrap(), "\x1b[200~界\x1b[201~".as_bytes());
    vt.feed(b"\x1b[?2004l", None).unwrap();
    assert_eq!(vt.paste(multi).unwrap(), b"a b c d e  f ");
}

#[test]
fn fragmented_osc_cannot_read_or_change_clipboard_or_trigger_host_actions() {
    let mut vt = Emulator::new(Size::default()).unwrap();
    let mut replies = std::collections::VecDeque::new();
    for command in [
        "]52;c;YWJj",
        "]52;c;?",
        "]52;p;?",
        "]7;file:///test",
        "]9;note",
        "]777;notify;test;sample",
        "]8;;https://example.invalid",
        "]8;;",
    ] {
        for byte in format!("\x1b{command}\x1b\\").bytes() {
            vt.feed(&[byte], Some(&mut replies)).unwrap();
        }
    }
    assert!(replies.is_empty());
    vt.feed(b"OK\x1b[6n", Some(&mut replies)).unwrap();
    assert_eq!(replies.make_contiguous(), b"\x1b[1;3R");
    assert_eq!(vt.screen().unwrap().cursor, Some((2, 0)));
}
