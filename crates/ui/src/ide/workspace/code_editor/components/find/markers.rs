use super::{Document, Find, Ui, egui};
use egui::{Color32, Pos2, Rect, vec2};
use std::ops::Range;

const SIZE: f32 = 5.;
const ACTIVE: Color32 = Color32::from_rgb(255, 145, 42);
const OTHER: Color32 = Color32::from_rgb(177, 98, 41);

#[derive(Default)]
pub(super) struct Markers {
    slots: usize,
    groups: Vec<(usize, Range<usize>)>,
}

impl Find {
    pub(in crate::ide::workspace::code_editor) fn prepare_markers(&mut self, doc: &Document, map: Rect) {
        if self.revision != doc.revision() || self.hits.is_empty() {
            self.markers = Markers::default();
            return;
        }
        let slots = (map.height() / SIZE).floor().max(1.) as usize;
        if self.markers.slots == slots {
            return;
        }
        self.markers.slots = slots;
        self.markers.groups.clear();
        let lines = doc.line_count() as u64;
        let mut first = 0;
        // Skip directly to the next occupied band, even for millions of matches.
        while let Some(at) = self.hits.position(first) {
            let line = doc.char_to_line(at).unwrap() as u64;
            let slot = line * slots as u64 / lines;
            let next_line = ((slot + 1) * lines).div_ceil(slots as u64);
            let end = if next_line >= lines {
                self.hits.len()
            } else {
                self.hits.count_before(doc.line_to_char(next_line as usize).unwrap())
            };
            self.markers.groups.push((slot as usize, first..end));
            first = end;
        }
    }

    fn marker_rect(&self, map: Rect, slot: usize) -> Rect {
        let center = egui::pos2(
            map.right() - 2. - SIZE / 2.,
            map.top() + (slot as f32 + 0.5) * map.height() / self.markers.slots as f32,
        );
        Rect::from_center_size(center, vec2(SIZE, SIZE.min(map.height())))
    }

    pub(in super::super) fn marker_at(&self, map: Rect, pos: Pos2) -> Option<usize> {
        let (_, group) = self
            .markers
            .groups
            .iter()
            .find(|(slot, _)| self.marker_rect(map, *slot).expand2(vec2(2., 0.)).contains(pos))?;
        // Repeated clicks cycle through matches sharing a marker.
        Some(if group.contains(&self.index) && self.index + 1 < group.end {
            self.index + 1
        } else {
            group.start
        })
    }

    pub(in crate::ide::workspace::code_editor) fn paint_markers(&self, ui: &Ui, map: Rect) {
        let painter = ui.painter_at(map);
        for (slot, group) in &self.markers.groups {
            let color = if group.contains(&self.index) { ACTIVE } else { OTHER };
            painter.rect_filled(self.marker_rect(map, *slot), 0., color);
        }
    }
}

#[test]
fn dense_matches_are_bounded_by_map_height_and_regroup_on_resize() {
    let mut docs = app_editor::Session::default();
    let text = "xxxxxxxxxx\n".repeat(10000);
    docs.open(
        "sample".into(),
        app_editor::Buffer::build([text.as_str()], false, || false).unwrap(),
        (),
    );
    let doc = docs.active_mut().unwrap();
    let mut reader = super::Reader::default();
    reader.open_find(super::Mode::Find, doc);
    let find = reader.find.as_mut().unwrap();
    find.hits = doc.snapshot().find_literal("x", || false).unwrap();
    for height in [300., 600., 3.] {
        let map = Rect::from_min_size(Pos2::ZERO, vec2(80., height));
        find.prepare_markers(doc, map);
        assert_eq!(find.markers.groups.len(), (height / SIZE).max(1.) as usize);
        assert_eq!(find.markers.groups.last().unwrap().1.end, 100000);
        for (slot, group) in &find.markers.groups {
            let rect = find.marker_rect(map, *slot);
            assert!(map.contains_rect(rect));
            assert!(group.contains(&find.marker_at(map, rect.center()).unwrap()));
        }
    }
}
