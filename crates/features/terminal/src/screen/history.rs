use super::{Buffer, CellWide, Emulator, Error, Point, PointCoordinate, StyleColor};
use ghostty_vt::style::{Style, Underline};
use ghostty_vt::terminal::PointSpace;
use std::fmt::Write;

const MAX_ROWS: usize = 500;
const MAX_BYTES: usize = 64 * 1024;

// Reconstruct only the styling used by the renderer from the final grid cells.
fn write_style(line: &mut String, style: Style) {
    line.push_str("\x1b[0");
    for (enabled, code) in [
        (style.bold, ";1"),
        (style.faint, ";2"),
        (style.italic, ";3"),
        (style.underline != Underline::None, ";4"),
        (style.inverse, ";7"),
        (style.strikethrough, ";9"),
    ] {
        if enabled {
            line.push_str(code);
        }
    }
    for (code, color) in [(38, style.fg_color), (48, style.bg_color)] {
        match color {
            StyleColor::None => (),
            StyleColor::Palette(index) => write!(line, ";{code};5;{}", index.0).unwrap(),
            StyleColor::Rgb(rgb) => write!(line, ";{code};2;{};{};{}", rgb.r, rgb.g, rgb.b).unwrap(),
        }
    }
    line.push('m');
}

// Accept only the bounded SGR subset generated above, even for edited cache files.
fn allowed_style(params: &str) -> bool {
    if params.len() > 64 || !params.bytes().all(|b| b.is_ascii_digit() || b == b';') {
        return false;
    }
    let mut codes = params.split(';');
    if codes.next() != Some("0") {
        return false;
    }
    while let Some(code) = codes.next() {
        match code {
            "1" | "2" | "3" | "4" | "7" | "9" => (),
            "38" | "48" => {
                let count = match codes.next() {
                    Some("5") => 1,
                    Some("2") => 3,
                    _ => return false,
                };
                if !(0..count).all(|_| codes.next().is_some_and(|n| n.parse::<u8>().is_ok())) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn append_line(display: &mut String, line: &str) {
    let mut parts = line.split('\x1b');
    display.extend(parts.next().unwrap_or_default().chars().filter(|c| !c.is_control()));
    for mut part in parts {
        if let Some((params, text)) = part.strip_prefix('[').and_then(|s| s.split_once('m'))
            && allowed_style(params)
        {
            write!(display, "\x1b[{params}m").unwrap();
            part = text;
        }
        display.extend(part.chars().filter(|c| !c.is_control()));
    }
    display.push_str("\r\n");
}

impl Emulator {
    // The tracked cell follows scrolling and reflow, even in a hidden terminal.
    // A real erase invalidates it without having to intercept shell commands.
    pub(crate) fn take_history_cleared(&mut self) -> bool {
        let Some(marker) = &self.marker else { return false };
        let cleared = match marker.snapshot(&self.term) {
            Ok(Some(cell)) => cell.style().is_ok_and(|style| !style.inverse),
            Ok(None) => true,
            Err(_) => false,
        };
        if cleared {
            self.marker = None;
        }
        cleared
    }

    // The label can span multiple physical rows after a resize.
    fn marker_rows(&self, end: usize) -> Result<std::ops::Range<usize>, Error> {
        let Some(marker) = &self.marker else { return Ok(0..0) };
        let Some(start) = marker.point(PointSpace::Screen)? else {
            return Ok(0..0);
        };
        let first = start.y as usize;
        let mut last = first;
        while last + 1 < end {
            let point = Point::Screen(PointCoordinate { x: 0, y: last as u32 });
            if !self.term.grid_ref(point)?.row()?.is_wrapped()? {
                break;
            }
            last += 1;
        }
        Ok(first..last + 1)
    }

    pub(crate) fn history(&self) -> Result<String, Error> {
        if self.term.active_screen()? == Buffer::Alternate {
            return Ok(String::new());
        }
        // Read rendered cells, never the incoming PTY stream. Omit the current
        // prompt, including any wrapped portion of an unsubmitted command.
        let end = self.term.scrollback_rows()? + usize::from(self.term.cursor_y()?);
        let marker = self.marker_rows(end)?;
        let default = Style::default();
        let mut lines = Vec::new();
        let mut bytes = 0;
        let mut skipping = true;
        let mut chars = [' '; 32];
        for y in (end.saturating_sub(MAX_ROWS)..end).rev() {
            let at = |x| self.term.grid_ref(Point::Screen(PointCoordinate { x, y: y as u32 }));
            let row = at(0)?.row()?;
            let wrapped = row.is_wrapped()?;
            if marker.contains(&y) {
                continue;
            }
            if skipping && wrapped {
                continue;
            }
            skipping = false;
            let mut line = String::new();
            let mut previous = default;
            let mut text_end = 0;
            for x in 0..self.size.columns {
                let grid = at(x)?;
                let cell = grid.cell()?;
                if !matches!(cell.wide()?, CellWide::Narrow | CellWide::Wide) {
                    continue;
                }
                let style = grid.style()?;
                if !cell.has_text()? || style.invisible {
                    line.push(' ');
                    continue;
                }
                if previous != style {
                    write_style(&mut line, style);
                    previous = style;
                }
                match grid.graphemes(&mut chars) {
                    Ok(n) => line.extend(chars[..n].iter().filter(|c| !c.is_control())),
                    Err(ghostty_vt::error::Error::OutOfSpace { .. }) => line.push('�'),
                    Err(error) => return Err(error.into()),
                }
                if !line.ends_with(' ') {
                    text_end = line.len();
                }
            }
            if !wrapped {
                line.truncate(text_end);
            }
            if line.contains('\x1b') && !line.ends_with("\x1b[0m") {
                line.push_str("\x1b[0m");
            }
            if !wrapped {
                line.push('\n');
            }
            bytes += line.len();
            if bytes > MAX_BYTES {
                break;
            }
            lines.push(line);
        }
        lines.reverse();
        Ok(lines.concat().trim_matches('\n').to_owned())
    }

    pub(crate) fn restore_history(&mut self, text: &str, marker: &str) -> Result<(), Error> {
        // Even a modified cache cannot inject terminal modes or send input to the PTY.
        if text.len() > MAX_BYTES || text.lines().count() > MAX_ROWS {
            return Ok(());
        }
        let mut display = String::new();
        for line in text.lines() {
            append_line(&mut display, line);
        }
        self.feed(display.as_bytes(), None)?;
        self.marker = Some(self.term.track_grid_ref(Point::Active(PointCoordinate {
            x: 0,
            y: self.term.cursor_y()?.into(),
        }))?);
        display.clear();
        display.push_str("\x1b[0;7m ");
        display.extend(marker.chars().filter(|c| !c.is_control()));
        display.push_str(" \x1b[0m\r\n");
        self.feed(display.as_bytes(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size;

    #[test]
    fn history_is_bounded_and_independent_of_viewport_and_input() {
        let mut vt = Emulator::new(Size {
            columns: 20,
            rows: 4,
            ..Default::default()
        })
        .unwrap();
        for i in 0..510 {
            vt.feed(format!("line {i}\r\n").as_bytes(), None).unwrap();
        }
        vt.feed("界\x1b[8mhidden\x1b[0m\r\n> unsubmitted wrapped text".as_bytes(), None)
            .unwrap();
        vt.scroll(-300);
        let history = vt.history().unwrap();
        assert!(history.lines().count() <= MAX_ROWS);
        assert!(!history.starts_with("line 0\n"));
        assert!(history.ends_with("line 509\n界"));
        vt.feed(b"\x1b[?1049h", None).unwrap();
        assert!(vt.history().unwrap().is_empty());
    }

    #[test]
    fn styles_round_trip_and_restore_markers_do_not_accumulate() {
        let mut vt = Emulator::new(Size::default()).unwrap();
        vt.feed(b"\x1b[1;32;48;2;12;45;67mOK\x1b[0m done\r\n>", None).unwrap();
        let history = vt.history().unwrap();
        let mut next = Emulator::new(Size::default()).unwrap();
        next.restore_history(&history, "restored").unwrap();
        let screen = next.screen().unwrap();
        let ok = &screen.rows[0][0];
        assert!(ok.bold);
        assert_eq!(ok.foreground, crate::Color::Indexed(2));
        assert_eq!(ok.background, crate::Color::Rgb(12, 45, 67));
        assert_eq!(screen.rows[0][3].foreground, crate::Color::Default);
        assert_eq!(next.history().unwrap(), history);
        next.resize(Size {
            columns: 8,
            rows: 8,
            ..Default::default()
        })
        .unwrap();
        assert!(!next.take_history_cleared());
        assert_eq!(next.history().unwrap(), history);
    }

    #[test]
    fn clear_is_detected_once_after_scroll_reflow_and_alternate_screen() {
        let mut vt = Emulator::new(Size::default()).unwrap();
        vt.restore_history("old", "restored").unwrap();
        vt.feed(b"\x1b[?1049h\x1b[H\x1b[2J\x1b[3J", None).unwrap();
        assert!(!vt.take_history_cleared());
        vt.feed(b"\x1b[?1049l", None).unwrap();
        vt.resize(Size {
            rows: 3,
            columns: 36,
            ..Default::default()
        })
        .unwrap();
        vt.feed(b"a\r\nb\r\nc\r\nd\r\n", None).unwrap();
        assert!(!vt.take_history_cleared());
        for byte in b"\x1b[H\x1b[2J\x1b[3J" {
            vt.feed(&[*byte], None).unwrap();
        }
        assert!(vt.take_history_cleared());
        assert!(!vt.take_history_cleared());
        vt.feed(b"new\r\n>", None).unwrap();
        assert_eq!(vt.history().unwrap(), "new");
    }

    #[test]
    fn cached_text_cannot_switch_modes() {
        let mut vt = Emulator::new(Size::default()).unwrap();
        vt.restore_history("output\x1b[?1049h\x1b[?2004h", "restored").unwrap();
        let screen = vt.screen().unwrap();
        assert!(!screen.alternate && !screen.bracketed_paste);
        assert_eq!(screen.cursor, Some((0, 2)));
    }
}
