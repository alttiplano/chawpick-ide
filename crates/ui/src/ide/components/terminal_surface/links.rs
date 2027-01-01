use super::{Grid, Response, Screen, Ui};
use app_design::theme::Palette;
use app_i18n::{Language, Text};
use eframe::egui::{CursorIcon, Event, Modifiers, OpenUrl, PointerButton, Rect};
use std::ops::Range;
use url::Url;

#[derive(Default)]
pub(super) struct Links {
    pressed: Option<Link>,
}

#[derive(Clone, PartialEq)]
struct Link {
    cells: Range<usize>,
    url: Url,
}

fn follow(modifiers: Modifiers) -> bool {
    let primary = if cfg!(target_os = "macos") {
        modifiers.mac_cmd
    } else {
        modifiers.ctrl
    };
    primary && !modifiers.alt && !modifiers.shift
}

impl Links {
    pub(super) fn show(
        &mut self,
        ui: &Ui,
        response: Response,
        grid: &Grid,
        screen: &Screen,
        lang: Language,
    ) -> Response {
        let hovered = response
            .hover_pos()
            .filter(|_| !response.dragged() && !response.drag_stopped());
        let link = hovered.and_then(|pos| {
            let point = (pos - grid.rect.min) / grid.cell;
            Link::at(screen, point.y as usize, point.x as usize)
        });
        let Some(link) = link else {
            self.pressed = None;
            return response.on_hover_cursor(CursorIcon::Text);
        };

        // A process can replace the text between the press and the release.
        let clicked = response.clicked_by(PointerButton::Primary);
        let open = ui.input(|i| {
            for event in &i.events {
                if let Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed,
                    modifiers,
                    ..
                } = event
                {
                    if *pressed {
                        self.pressed = follow(*modifiers).then(|| link.clone());
                    } else {
                        return self.pressed.take().as_ref() == Some(&link) && clicked && follow(*modifiers);
                    }
                }
            }
            false
        });
        if open {
            ui.ctx().open_url(OpenUrl::new_tab(link.url.as_str()));
        }
        link.underline(ui, grid, usize::from(screen.size.columns));
        let cursor = if ui.input(|i| follow(i.modifiers)) {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Text
        };
        response.on_hover_cursor(cursor).on_hover_ui_at_pointer(|ui| {
            let modifier = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
            ui.label(lang.text_with(Text::TerminalFollowLink, &[("modifier", modifier)]));
        })
    }
}

impl Link {
    fn underline(&self, ui: &Ui, grid: &Grid, columns: usize) {
        let painter = ui.painter_at(grid.rect);
        let color = Palette::of(ui.ctx()).foreground;
        for row in self.cells.start / columns..=(self.cells.end - 1) / columns {
            let start = self.cells.start.saturating_sub(row * columns);
            let end = (self.cells.end - row * columns).min(columns);
            let rect = Rect::from_min_max(grid.position(start, row), grid.position(end, row + 1));
            painter.hline(rect.x_range(), rect.bottom() - 1., (1., color));
        }
    }

    fn at(screen: &Screen, row: usize, column: usize) -> Option<Self> {
        // Limit work even when a program prints an unbroken stream across many rows.
        const LIMIT: usize = 4096;
        let columns = usize::from(screen.size.columns);
        if column >= columns || row >= screen.rows.len() {
            return None;
        }
        let part = |index: usize| {
            let cell = screen.rows.get(index / columns)?.get(index % columns)?;
            if cell.hidden {
                return None;
            }
            if cell.width == 0 {
                return Some("");
            }
            let text = cell.text.as_str();
            (!text.is_empty() && !text.contains(|c: char| c.is_whitespace() || c.is_control() || "<>\"'`".contains(c)))
                .then_some(text)
        };
        let continues = |index: usize| !index.is_multiple_of(columns) || screen.wrapped[index / columns - 1];
        let hovered = row * columns + column;
        part(hovered)?;
        let mut start = hovered;
        while start > 0 && continues(start) && part(start - 1).is_some() {
            start -= 1;
            if hovered - start >= LIMIT {
                return None;
            }
        }
        while matches!(part(start)?, "(" | "[" | "{") {
            start += 1;
        }
        if start > hovered || !part(start)?.eq_ignore_ascii_case("h") {
            return None;
        }

        // Cell offsets differ from string offsets for wide and combining characters.
        let mut raw = String::new();
        let mut end = start;
        while end == start || continues(end) {
            let Some(text) = part(end) else {
                if end == screen.rows.len() * columns {
                    return None; // The remainder of a wrapped link is outside the viewport.
                }
                break;
            };
            if raw.len() + text.len() > LIMIT {
                return None;
            }
            raw.push_str(text);
            end += 1;
        }
        let trimmed = trim_suffix(&raw);
        end -= raw.len() - trimmed.len();
        if hovered >= end {
            return None;
        }
        let (scheme, rest) = trimmed.split_once("://")?;
        if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            || rest.starts_with(['/', '?', '#'])
            || rest.contains('\\')
        {
            return None;
        }
        let url = Url::parse(trimmed).ok()?;
        (url.has_host() && url.username().is_empty() && url.password().is_none())
            .then_some(Self { cells: start..end, url })
    }
}

fn trim_suffix(mut text: &str) -> &str {
    // Keep matching brackets in paths and IPv6 hosts, but drop surrounding punctuation.
    for (left, right) in [('(', ')'), ('[', ']'), ('{', '}')] {
        text = text.trim_end_matches(['.', ',', ':', ';', '!']);
        let extra = text.matches(right).count().saturating_sub(text.matches(left).count());
        for _ in 0..extra {
            let Some(shorter) = text.strip_suffix(right) else { break };
            text = shorter;
        }
    }
    text
}
