use app_i18n::Language;
use app_voice::Voice;
use eframe::egui::{Color32, FontId, Pos2, Rect, Ui, Vec2, lerp, vec2};

use super::orbs::REACH;
use crate::theme;

/// What the pointer can act on. Directions are -1 to the left and 1 to the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Side(i32),
    Arrow(i32),
    Mark(usize),
}

/// A centered line of text. `top` is the middle of its top edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub top: Vec2,
    pub size: f32,
    /// The text is truncated past this width.
    pub room: f32,
}

/// Where a voice is drawn. `presence` fades it in and out past the sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub center: Vec2,
    pub size: f32,
    pub name: Line,
    pub accent: Line,
    pub presence: f32,
}

/// Everything at rest. Distances start at `top`.
#[derive(Debug)]
pub struct Layout {
    /// The middle of the carousel's top edge. The screen sets it.
    pub top: Pos2,
    /// Between the title and the carousel.
    pub gap: f32,
    pub height: f32,
    half_width: f32,
    selected: Pose,
    // The voice on the right. The left one mirrors it.
    side: Pose,
    arrow: f32,
    marks: f32,
    count: usize,
}

// ----------------------------- MARK: Sizing

impl Layout {
    /// The least height, with the gap under the title.
    pub fn min_height(ui: &Ui, language: Language) -> f32 {
        let texts = Texts::new(ui, language, 0.0);
        texts.fixed_height() + theme::ORB_MIN
    }

    /// Fits the carousel and the gap over it in `room`.
    pub fn new(ui: &Ui, language: Language, room: Vec2) -> Self {
        let width = room.x.min(theme::CAROUSEL_WIDTH);
        let texts = Texts::new(ui, language, width.min(room.y * theme::CAROUSEL_ASPECT));
        let orb = (theme::ORB_SHARE * width)
            .min(room.y - texts.fixed_height())
            .max(theme::ORB_MIN);

        // Spare height opens the gaps in step, up to their full size.
        let [title, label, accent, control, mark] = GAPS;
        let spare = room.y - texts.fixed_height() - orb;
        let most: f32 = GAPS.iter().map(|[least, full]| full - least).sum();
        let open = (spare / most).clamp(0.0, 1.0);
        let open = |[least, full]: [f32; 2]| lerp(least..=full, open);

        let scale = orb / theme::ORB_SHARE;
        let side = theme::SIDE_ORB_SHARE * scale;
        let middle = orb / 2.0;
        let name_top = orb + open(label);
        let accent_top = name_top + texts.name.y + open(accent);
        let side_name_top = middle + side / 2.0 + open(label);
        let side_accent_top = side_name_top + texts.side_name.y + open(accent);

        // How far from the middle a side line starts, clear of the sphere and the center labels.
        let clear = |top: f32, height: f32| {
            let reach = REACH * orb;
            let sphere = (reach * reach - (top - middle).powi(2)).max(0.0).sqrt();
            let name = (top + height > name_top).then_some(texts.name.x / 2.0);
            let accent = (top + height > accent_top).then_some(texts.accent.x / 2.0);
            sphere.max(name.unwrap_or(0.0)).max(accent.unwrap_or(0.0)) + theme::CAROUSEL_LABEL_GAP
        };
        let name_from = clear(side_name_top, texts.side_name.y);
        let accent_from = clear(side_accent_top, texts.accent.y);
        let half = width / 2.0;
        // Short wide rooms take small spheres, so the labels may need them farther apart.
        let offset = (theme::ORB_SPREAD * scale)
            .max(name_from + texts.side_name.x / 2.0)
            .max(accent_from + texts.accent.x / 2.0)
            .min(half - REACH * side - 2.0 * theme::CAROUSEL_CHEVRON_GAP[0]);
        let line = |from: f32, top: f32, size: f32, width: f32| {
            let room = (half - from).max(0.0);
            let width = width.min(room);
            let x = offset.min(half - width / 2.0).max(from + width / 2.0);
            Line {
                top: vec2(x, top),
                size,
                room,
            }
        };
        let centered = |top: f32, size: f32| Line {
            top: vec2(0.0, top),
            size,
            room: 2.0 * half,
        };

        let selected = Pose {
            center: vec2(0.0, middle),
            size: orb,
            name: centered(name_top, texts.sizes[0]),
            accent: centered(accent_top, texts.sizes[2]),
            presence: 1.0,
        };
        let beside = Pose {
            center: vec2(offset, middle),
            size: side,
            name: line(name_from, side_name_top, texts.sizes[1], texts.side_name.x),
            accent: line(accent_from, side_accent_top, texts.sizes[2], texts.accent.x),
            presence: 1.0,
        };
        let outer = offset + REACH * side;
        let edge = (outer + 2.0 * theme::CAROUSEL_CHEVRON_GAP[1]).min(half);
        let marks = accent_top + texts.accent.y + open(control);
        Self {
            top: Pos2::ZERO,
            gap: open(title),
            height: marks + open(mark),
            half_width: edge
                .max(beside.name.top.x + texts.side_name.x.min(beside.name.room) / 2.0)
                .max(beside.accent.top.x + texts.accent.x.min(beside.accent.room) / 2.0),
            selected,
            side: beside,
            arrow: f32::midpoint(outer, edge),
            marks,
            count: app_voice::voices(language).len(),
        }
    }
}

// Least and full size of the gaps under the title, the sphere and the name, then the room for a
// future playback button, and the row of marks.
const GAPS: [[f32; 2]; 5] = [
    [theme::PICKER_MIN_GAP, theme::TITLE_GAP],
    [3.0, 7.0],
    [1.0, 3.0],
    [0.0, theme::PLAY_ROOM],
    [theme::MARK_MIN_ROW, theme::MARK_ROW],
];

struct Texts {
    // Font sizes of the selected name, the side names and the accents.
    sizes: [f32; 3],
    name: Vec2,
    side_name: Vec2,
    accent: Vec2,
}

/// The largest name or accent of a language, so the layout stays put between voices.
fn largest(ui: &Ui, language: Language, size: f32, text: impl Fn(&Voice) -> &'static str) -> Vec2 {
    app_voice::voices(language).iter().fold(Vec2::ZERO, |largest, voice| {
        let font = FontId::proportional(size);
        let text = ui
            .painter()
            .layout_no_wrap(text(voice).to_owned(), font, Color32::PLACEHOLDER);
        largest.max(text.size())
    })
}

impl Texts {
    fn new(ui: &Ui, language: Language, width: f32) -> Self {
        let sizes = [theme::VOICE_NAME, theme::VOICE_SIDE_NAME, theme::VOICE_ACCENT]
            .map(|(share, least, most)| (share * width).clamp(least, most).round());
        Self {
            sizes,
            name: largest(ui, language, sizes[0], |voice| voice.name),
            side_name: largest(ui, language, sizes[1], |voice| voice.name),
            accent: largest(ui, language, sizes[2], |voice| language.text(voice.accent)),
        }
    }

    /// The least height of everything but the spheres.
    fn fixed_height(&self) -> f32 {
        GAPS.iter().map(|[least, _]| least).sum::<f32>() + self.name.y + self.accent.y
    }
}

// ----------------------------- MARK: Positions

impl Layout {
    pub fn rect(&self) -> Rect {
        let size = vec2(2.0 * self.half_width, self.height);
        Rect::from_min_size(self.top - vec2(self.half_width, 0.0), size)
    }

    /// A voice `place` steps away from the center, also on its way between two resting places.
    pub fn pose(&self, place: f32) -> Pose {
        let aside = place.abs().min(1.0);
        // Past the sides a voice drifts outward while it fades and shrinks.
        let away = (place.abs() - 1.0).clamp(0.0, 1.0);
        let drift = theme::ORB_EXIT_DRIFT * self.side.size * away;
        let across = |x: f32| place.signum() * (x * aside + drift);
        let line = |from: &Line, to: &Line| Line {
            top: vec2(across(to.top.x), lerp(from.top.y..=to.top.y, aside)),
            size: lerp(from.size..=to.size, aside).round(),
            room: lerp(from.room..=to.room, aside),
        };
        Pose {
            center: vec2(across(self.side.center.x), self.selected.center.y),
            size: lerp(self.selected.size..=self.side.size, aside) * lerp(1.0..=theme::ORB_EXIT_SCALE, away),
            name: line(&self.selected.name, &self.side.name),
            accent: line(&self.selected.accent, &self.side.accent),
            presence: 1.0 - away,
        }
    }

    /// The middle of a chevron.
    pub fn arrow(&self, direction: i32) -> Pos2 {
        self.top + vec2(direction as f32 * self.arrow, self.selected.center.y)
    }

    /// The clickable cell around a mark.
    pub fn mark(&self, index: usize) -> Rect {
        let left = (index as f32 - self.count as f32 / 2.0) * theme::MARK_CELL;
        let size = vec2(theme::MARK_CELL, self.height - self.marks);
        Rect::from_min_size(self.top + vec2(left, self.marks), size)
    }

    pub fn target(&self, pos: Pos2) -> Option<Target> {
        let at = pos - self.top;
        if at.y >= self.marks {
            return (0..self.count)
                .find(|&index| self.mark(index).contains(pos))
                .map(Target::Mark);
        }
        let direction = if at.x < 0.0 { -1 } else { 1 };
        let chevron = theme::CAROUSEL_CHEVRON_TARGET / 2.0;
        if at.x.abs() >= self.arrow - chevron.x && (at.y - self.side.center.y).abs() <= chevron.y {
            return Some(Target::Arrow(direction));
        }
        // From the top of the side sphere to the bottom of its accent.
        let sphere = self.side.center.y - self.side.size / 2.0;
        let labels = self.side.accent.top.y + 1.5 * self.side.accent.size;
        let beside = at.x.abs() > self.selected.size / 2.0 && (sphere..=labels).contains(&at.y);
        beside.then_some(Target::Side(direction))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Window;

    fn layout(language: Language, room: Vec2) -> (Layout, Texts) {
        let window = Window::new(vec2(1000.0, 800.0), 1.0, 1.0);
        let mut built = None;
        window.frame(Vec::new(), |ui| {
            let width = room.x.min(theme::CAROUSEL_WIDTH).min(room.y * theme::CAROUSEL_ASPECT);
            built = Some((Layout::new(ui, language, room), Texts::new(ui, language, width)));
        });
        built.unwrap()
    }

    #[test]
    fn a_roomy_column_keeps_the_approved_proportions() {
        for width in [528.0, 700.0] {
            let (layout, _) = layout(Language::English, vec2(width, 620.0));
            let (center, side) = (layout.pose(0.0), layout.pose(1.0));
            assert!((center.size - 0.42 * width).abs() < 0.01);
            assert!((side.size - 0.23 * width).abs() < 0.01);
            assert!((side.center.x - 0.32 * width).abs() < 0.01);
            assert_eq!(layout.gap, theme::TITLE_GAP);
            // A playback button fits between the accent and the marks.
            let accent = center.accent.top.y + 1.2 * center.accent.size;
            assert!(layout.marks - accent >= 60.0);
        }
    }

    #[test]
    fn nothing_overlaps_or_leaves_the_room_at_any_size() {
        for language in Language::ALL {
            for room in [
                vec2(214.0, 235.0),
                vec2(248.0, 235.0),
                vec2(280.0, 108.0),
                vec2(390.0, 160.0),
                vec2(528.0, 595.0),
                vec2(900.0, 300.0),
                vec2(1200.0, 900.0),
            ] {
                let (layout, texts) = layout(language, room);
                let at = format!("{language:?} in {room:?}: {layout:#?}");
                assert!(layout.gap + layout.height <= room.y + 0.01, "{at}");
                assert!(2.0 * layout.half_width <= room.x + 0.01, "{at}");

                let rect = |line: Line, size: Vec2| {
                    let width = size.x.min(line.room);
                    Rect::from_min_size(Pos2::ZERO + line.top - vec2(width / 2.0, 0.0), vec2(width, size.y))
                };
                let (center, side) = (layout.pose(0.0), layout.pose(1.0));
                let middle = [rect(center.name, texts.name), rect(center.accent, texts.accent)];
                let beside = [rect(side.name, texts.side_name), rect(side.accent, texts.accent)];
                for (text, whole) in beside.into_iter().zip([texts.side_name, texts.accent]) {
                    assert!(text.right() <= layout.half_width + 0.01, "{at}");
                    assert!(text.width() >= 0.6 * whole.x, "{at}");
                    for other in middle {
                        assert!(!text.intersects(other), "{text:?} over {other:?}, {at}");
                    }
                }
                // The center stays dominant and the spheres apart.
                assert!(center.size > 1.5 * side.size, "{at}");
                assert!(side.center.x > REACH * (center.size + side.size), "{at}");
                assert!(layout.arrow > side.center.x + REACH * side.size, "{at}");
                assert!(layout.marks >= middle[1].bottom(), "{at}");
            }
        }
    }

    #[test]
    fn a_voice_fades_out_past_the_sides_so_the_ring_closes_unseen() {
        let (layout, _) = layout(Language::English, vec2(528.0, 595.0));
        assert_eq!((layout.pose(2.0).presence, layout.pose(-2.0).presence), (0.0, 0.0));
        for place in [-1.0, 0.0, 1.0] {
            assert_eq!(layout.pose(place).presence, 1.0);
        }
        let mut before = layout.pose(-2.0);
        for step in 1..=400 {
            let pose = layout.pose(step as f32 / 100.0 - 2.0);
            assert!(pose.center.x >= before.center.x);
            assert!(pose.center.x - before.center.x < 3.0);
            assert!((pose.size - before.size).abs() < 2.0);
            before = pose;
        }
    }
}
