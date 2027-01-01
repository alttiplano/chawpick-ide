mod history;

use crate::{Error, Input, Paste, Size, input::Encoders};
use ghostty_vt::{
    Terminal,
    render::{Dirty, RenderState, RowIterator},
    screen::{CellWide, Screen as Buffer},
    style::StyleColor,
    terminal::{ClipboardWritePolicy, Event, Mode, Options, Point, PointCoordinate, ScrollViewport},
};
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

impl From<StyleColor> for Color {
    fn from(value: StyleColor) -> Self {
        match value {
            StyleColor::None => Self::Default,
            StyleColor::Palette(index) => Self::Indexed(index.0),
            StyleColor::Rgb(rgb) => Self::Rgb(rgb.r, rgb.g, rgb.b),
        }
    }
}

pub struct Cell {
    pub text: String,
    /// Zero denotes a spacer belonging to a double-width character.
    pub width: u8,
    pub foreground: Color,
    pub background: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
    pub faint: bool,
    pub hidden: bool,
    pub strikethrough: bool,
}

/// Immutable viewport. Unmodified rows are shared across consecutive frames.
/// Coordinates are zero-based (column, row). Ghostty keeps a 16 MiB scrollback
/// budget and a 10,000-line target, pruning at page boundaries.
pub struct Screen {
    pub size: Size,
    pub rows: Vec<Arc<[Cell]>>,
    /// Rows that continue onto the next line without a hard line break.
    pub wrapped: Vec<bool>,
    pub cursor: Option<(u16, u16)>,
    pub history_rows: usize,
    pub alternate: bool,
    pub bracketed_paste: bool,
    pub mouse_tracking: bool,
    pub focus_reporting: bool,
    pub application_cursor: bool,
    pub keyboard_flags: u8,
}

impl Screen {
    pub fn reports_key_releases(&self) -> bool {
        self.keyboard_flags & ghostty_vt::key::KittyKeyFlags::REPORT_EVENTS.bits() != 0
    }
}

impl From<ghostty_vt::error::Error> for Error {
    fn from(_: ghostty_vt::error::Error) -> Self {
        Self::Emulator
    }
}

pub(crate) struct Emulator {
    marker: Option<ghostty_vt::screen::TrackedGridRef>,
    term: Terminal,
    encoders: Encoders,
    render: RenderState,
    iter: RowIterator,
    rows: Vec<Arc<[Cell]>>,
    wrapped: Vec<bool>,
    size: Size,
}

impl Emulator {
    pub fn new(size: Size) -> Result<Self, Error> {
        let mut term = Terminal::new(Options {
            cols: size.columns,
            rows: size.rows,
            max_scrollback: 16 * 1024 * 1024,
        })?;
        term.set_scrollback_max_lines(Some(10_000))?;
        term.set_clipboard_write_policy(ClipboardWritePolicy::Deny);
        term.resize(size.columns, size.rows, size.cell_width.into(), size.cell_height.into())?;
        Ok(Self {
            marker: None,
            term,
            encoders: Encoders::new()?,
            render: RenderState::new()?,
            iter: RowIterator::new()?,
            rows: Vec::new(),
            wrapped: Vec::new(),
            size,
        })
    }

    pub fn resize(&mut self, size: Size) -> Result<(), Error> {
        self.term
            .resize(size.columns, size.rows, size.cell_width.into(), size.cell_height.into())?;
        self.rows.clear();
        self.size = size;
        Ok(())
    }

    pub fn scroll(&mut self, lines: isize) {
        self.term.scroll_viewport(ScrollViewport::Delta(lines));
    }

    pub fn encode(&mut self, input: Input) -> Result<Vec<u8>, Error> {
        self.encoders.encode(&self.term, self.size, input)
    }

    pub fn paste(&self, paste: Paste) -> Result<Vec<u8>, Error> {
        paste.encode(self.term.mode(Mode::BRACKETED_PASTE)?)
    }

    pub fn follow_input(&mut self) -> Result<bool, Error> {
        if self.term.is_viewport_active()? {
            return Ok(false);
        }
        self.term.scroll_viewport(ScrollViewport::Bottom);
        Ok(true)
    }

    pub fn feed(&mut self, data: &[u8], mut replies: Option<&mut VecDeque<u8>>) -> Result<(), Error> {
        self.term.vt_write(data);
        if self.term.has_vt_processing_error()? {
            return Err(Error::Emulator);
        }
        // Only terminal query responses cross back to the child. OSC must
        // never change the host clipboard, project, or desktop notifications.
        for event in self.term.events() {
            if let Event::PtyWrite(bytes) = event
                && let Some(queue) = &mut replies
            {
                queue.extend(bytes);
            }
        }
        Ok(())
    }

    pub fn screen(&mut self) -> Result<Arc<Screen>, Error> {
        let snapshot = self.render.update(&self.term)?;
        if self.rows.is_empty() || snapshot.dirty()? == Dirty::Full {
            self.rows.clear();
            self.wrapped.clear();
            for y in 0..self.size.rows {
                self.rows.push(row(&self.term, y, self.size.columns)?);
                self.wrapped.push(wrapped(&self.term, y)?);
            }
        } else {
            let mut iter = self.iter.update(&snapshot)?;
            while let Some((y, _)) = iter.next_dirty() {
                let target = self.rows.get_mut(usize::from(y)).ok_or(Error::Emulator)?;
                *target = row(&self.term, y, self.size.columns)?;
                self.wrapped[usize::from(y)] = wrapped(&self.term, y)?;
            }
        }
        let cursor = if snapshot.cursor_visible()? {
            snapshot.cursor_viewport()?.map(|pos| (pos.x, pos.y))
        } else {
            None
        };
        snapshot.clean()?;
        Ok(Arc::new(Screen {
            size: self.size,
            rows: self.rows.clone(),
            wrapped: self.wrapped.clone(),
            cursor,
            history_rows: self.term.scrollback_rows()?,
            alternate: self.term.active_screen()? == Buffer::Alternate,
            bracketed_paste: self.term.mode(Mode::BRACKETED_PASTE)?,
            mouse_tracking: self.term.is_mouse_tracking()?,
            focus_reporting: self.term.mode(Mode::FOCUS_EVENT)?,
            application_cursor: self.term.mode(Mode::DECCKM)?,
            keyboard_flags: self.term.kitty_keyboard_flags()?.bits(),
        }))
    }
}

fn wrapped(term: &Terminal, y: u16) -> Result<bool, Error> {
    Ok(term
        .grid_ref(Point::Viewport(PointCoordinate { x: 0, y: y.into() }))?
        .row()?
        .is_wrapped()?)
}

fn row(term: &Terminal, y: u16, columns: u16) -> Result<Arc<[Cell]>, Error> {
    let mut cells = Vec::with_capacity(columns.into());
    let mut chars = vec![' '; 8];
    for x in 0..columns {
        let grid = term.grid_ref(Point::Viewport(PointCoordinate { x, y: y.into() }))?;
        let width = match grid.cell()?.wide()? {
            CellWide::Wide => 2,
            CellWide::Narrow => 1,
            _ => 0,
        };
        let count = match grid.graphemes(&mut chars) {
            Err(ghostty_vt::error::Error::OutOfSpace { required }) => {
                chars.resize(required, ' ');
                grid.graphemes(&mut chars)?
            }
            result => result?,
        };
        let style = grid.style()?;
        cells.push(Cell {
            text: chars[..count].iter().collect(),
            width,
            foreground: style.fg_color.into(),
            background: style.bg_color.into(),
            bold: style.bold,
            italic: style.italic,
            underline: style.underline != ghostty_vt::style::Underline::None,
            inverse: style.inverse,
            faint: style.faint,
            hidden: style.invisible,
            strikethrough: style.strikethrough,
        });
    }
    Ok(cells.into())
}
