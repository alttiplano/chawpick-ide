use super::{Buffer, CellWide, Emulator, Error, Point, PointCoordinate};

const MAX_ROWS: usize = 500;
const MAX_BYTES: usize = 64 * 1024;

impl Emulator {
    pub(crate) fn history(&self) -> Result<String, Error> {
        if self.term.active_screen()? == Buffer::Alternate {
            return Ok(String::new());
        }
        // Read rendered cells, never the incoming PTY stream. Omit the current
        // prompt, including any wrapped portion of an unsubmitted command.
        let end = self.term.scrollback_rows()? + usize::from(self.term.cursor_y()?);
        let mut lines = Vec::new();
        let mut bytes = 0;
        let mut skipping = true;
        let mut chars = [' '; 32];
        for y in (end.saturating_sub(MAX_ROWS)..end).rev() {
            let at = |x| self.term.grid_ref(Point::Screen(PointCoordinate { x, y: y as u32 }));
            let wrapped = at(0)?.row()?.is_wrapped()?;
            if skipping && wrapped {
                continue;
            }
            skipping = false;
            let mut line = String::new();
            for x in 0..self.size.columns {
                let grid = at(x)?;
                let cell = grid.cell()?;
                if !matches!(cell.wide()?, CellWide::Narrow | CellWide::Wide) {
                    continue;
                }
                if !cell.has_text()? || grid.style()?.invisible {
                    line.push(' ');
                    continue;
                }
                match grid.graphemes(&mut chars) {
                    Ok(n) => line.extend(chars[..n].iter().filter(|c| !c.is_control())),
                    Err(ghostty_vt::error::Error::OutOfSpace { .. }) => line.push('�'),
                    Err(error) => return Err(error.into()),
                }
            }
            if !wrapped {
                line.truncate(line.trim_end_matches(' ').len());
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
            display.extend(line.chars().filter(|c| !c.is_control()));
            display.push_str("\r\n");
        }
        display.push_str("\x1b[7m ");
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
    fn cached_text_cannot_switch_modes() {
        let mut vt = Emulator::new(Size::default()).unwrap();
        vt.restore_history("output\x1b[?1049h\x1b[?2004h", "restored").unwrap();
        let screen = vt.screen().unwrap();
        assert!(!screen.alternate && !screen.bracketed_paste);
        assert_eq!(screen.cursor, Some((0, 2)));
    }
}
