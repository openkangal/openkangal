// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room a view has on its sheet (docs/design/drawing-views.md, "Where
//! a view goes"): inside the frame, clear of the title block and of what
//! stands there. One view, or several that keep their places to each other,
//! go to the nearest free place; one lined up with its parent only slides
//! along its line.

use crate::drawing::DrawingSheet;
use crate::drawing_pens::{MARGIN, MARGIN_LEFT};
use crate::drawing_view::title_block_size;
use glam::DVec2;

/// A box on the sheet: its lower left and upper right corner, mm.
pub type Rect = (DVec2, DVec2);

/// Views stay so far inside the frame.
const INSET: f64 = 5.0;
/// And so far from each other and from tables.
pub const CLEAR: f64 = 5.0;
/// The step places are looked for in.
const STEP: f64 = 2.5;
const TINY: f64 = 1e-6;

/// Do two boxes come nearer to each other than `clear`?
pub fn meets(a: Rect, b: Rect, clear: f64) -> bool {
    a.0.x < b.1.x + clear && b.0.x < a.1.x + clear && a.0.y < b.1.y + clear && b.0.y < a.1.y + clear
}

/// The box around both.
pub fn joined(a: Rect, b: Rect) -> Rect {
    (a.0.min(b.0), a.1.max(b.1))
}

/// `r` moved by `by`.
pub fn shifted(r: Rect, by: DVec2) -> Rect {
    (r.0 + by, r.1 + by)
}

/// The box around all of `rects`.
pub fn around(rects: &[Rect]) -> Option<Rect> {
    rects.iter().copied().reduce(joined)
}

/// The free part of a sheet.
#[derive(Clone, Debug)]
pub struct Room {
    /// Inside the frame; `None`: a table without edges.
    area: Option<Rect>,
    /// The title block.
    block: Option<Rect>,
    taken: Vec<Rect>,
}

impl Room {
    /// The room on `sheet` beside the boxes `taken`.
    pub fn on(sheet: &DrawingSheet, taken: Vec<Rect>) -> Room {
        let (size, title) = (sheet.size(), title_block_size(sheet));
        let corner = DVec2::new(size.x - MARGIN, MARGIN);
        Room {
            area: Some((
                DVec2::new(MARGIN_LEFT + INSET, MARGIN + INSET),
                size - DVec2::splat(MARGIN + INSET),
            )),
            block: (title.min_element() > 0.0).then(|| {
                (
                    DVec2::new(corner.x - title.x, corner.y),
                    DVec2::new(corner.x, corner.y + title.y),
                )
            }),
            taken,
        }
    }

    /// Room without a frame beside the boxes `taken`: how views stand to
    /// each other.
    pub fn open(taken: Vec<Rect>) -> Room {
        Room {
            area: None,
            block: None,
            taken,
        }
    }

    /// As it is without what stands on the sheet.
    pub fn empty(&self) -> Room {
        Room {
            taken: Vec::new(),
            ..self.clone()
        }
    }

    /// The width and height inside the frame.
    pub fn size(&self) -> DVec2 {
        self.area.map_or(DVec2::INFINITY, |a| a.1 - a.0)
    }

    /// The middle of what lies above the title block.
    pub fn middle(&self) -> DVec2 {
        let Some((lo, hi)) = self.area else {
            return DVec2::ZERO;
        };
        let foot = self.block.map_or(lo.y, |b| b.1.y.max(lo.y));
        (DVec2::new(lo.x, foot) + hi) / 2.0
    }

    /// Is `r` inside the frame and clear of everything?
    pub fn holds(&self, r: Rect) -> bool {
        let inside = self.area.is_none_or(|a| {
            r.0.cmpge(a.0 - DVec2::splat(TINY)).all() && r.1.cmple(a.1 + DVec2::splat(TINY)).all()
        });
        inside
            && !self.block.is_some_and(|b| meets(r, b, -TINY))
            && !self.taken.iter().any(|t| meets(r, *t, CLEAR - TINY))
    }

    fn holds_all(&self, rects: &[Rect], by: DVec2) -> bool {
        rects.iter().all(|r| self.holds(shifted(*r, by)))
    }

    /// How far a box may move each way and stay inside the frame; `None`
    /// when it is larger.
    fn range(&self, whole: Rect) -> Option<Rect> {
        let area = self.area?;
        let (lo, hi) = (area.0 - whole.0, area.1 - whole.1);
        (lo - DVec2::splat(TINY))
            .cmple(hi)
            .all()
            .then_some((lo.min(hi), hi))
    }

    /// The shortest move that puts `rects`, which keep their places to each
    /// other, where they are free: none when they are already. Off their row
    /// and column costs a little more.
    pub fn nearest(&self, rects: &[Rect]) -> Option<DVec2> {
        if self.holds_all(rects, DVec2::ZERO) {
            return Some(DVec2::ZERO);
        }
        let (lo, hi) = self.range(around(rects)?)?;
        let steps = |lo: f64, hi: f64| {
            let first = (lo / STEP).ceil() as i64;
            let last = (hi / STEP).floor() as i64;
            let mut out: Vec<f64> = (first..=last).map(|i| i as f64 * STEP).collect();
            out.extend([lo, hi]);
            out
        };
        let rows = steps(lo.y, hi.y);
        let mut best: Option<(f64, DVec2)> = None;
        for x in steps(lo.x, hi.x) {
            for y in &rows {
                let by = DVec2::new(x, *y);
                let aside = if x != 0.0 && *y != 0.0 { 1.0 } else { 0.0 };
                let far = by.length() + aside;
                if best.is_none_or(|b| far < b.0) && self.holds_all(rects, by) {
                    best = Some((far, by));
                }
            }
        }
        best.map(|(_, by)| by)
    }

    /// The moves of `rects` into the corners of the frame and to the middle
    /// of its sides, those at which they are free: other places to try for
    /// them when something else needs the room beside them.
    pub fn edges(&self, rects: &[Rect]) -> Vec<DVec2> {
        let Some((lo, hi)) = around(rects).and_then(|r| self.range(r)) else {
            return Vec::new();
        };
        let mid = (lo + hi) / 2.0;
        let mut out = Vec::new();
        for x in [lo.x, mid.x, hi.x] {
            for y in [hi.y, mid.y, lo.y] {
                let by = DVec2::new(x, y);
                if self.holds_all(rects, by) {
                    out.push(by);
                }
            }
        }
        out
    }

    /// How far `rect` moves along `side` (a unit vector) until it is free:
    /// it stays in line. `None` when it leaves the frame before.
    pub fn along(&self, rect: Rect, side: DVec2) -> Option<f64> {
        // Past the farthest thing there is, or the frame.
        let taken = around(&self.taken).unwrap_or(rect);
        let whole = joined(rect, self.area.unwrap_or(taken));
        let reach = (whole.1 - whole.0).length() + (rect.1 - rect.0).length() + 2.0 * CLEAR;
        (0..=(reach / STEP).ceil() as usize)
            .map(|i| i as f64 * STEP)
            .find(|t| self.holds(shifted(rect, side * *t)))
    }

    /// Where `rect` goes when nothing is free: to the nearest place inside
    /// the frame, over what stands there; larger than the frame, its top left
    /// corner stays on the sheet.
    pub fn forced(&self, rect: Rect) -> DVec2 {
        let mut empty = self.empty();
        if let Some(by) = empty.nearest(&[rect]) {
            return by;
        }
        empty.block = None;
        if let Some(by) = empty.nearest(&[rect]) {
            return by;
        }
        let Some(area) = self.area else {
            return DVec2::ZERO;
        };
        let shift = |lo: f64, hi: f64, min: f64, max: f64, top: bool| {
            if hi - lo <= max - min {
                (min - lo).max(0.0) + (max - hi).min(0.0)
            } else if top {
                max - hi
            } else {
                min - lo
            }
        };
        DVec2::new(
            shift(rect.0.x, rect.1.x, area.0.x, area.1.x, false),
            shift(rect.0.y, rect.1.y, area.0.y, area.1.y, true),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Paper;

    fn a3() -> DrawingSheet {
        let mut sheet = DrawingSheet::new(1, "Sheet.1".into());
        sheet.paper = Paper::A3;
        sheet
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        (DVec2::new(x, y), DVec2::new(x + w, y + h))
    }

    #[test]
    fn a_view_in_line_slides_past_what_is_in_its_way() {
        let table = rect(200.0, 100.0, 50.0, 80.0);
        let room = Room::on(&a3(), vec![table]);
        let r = rect(150.0, 150.0, 60.0, 40.0);
        let t = room.along(r, DVec2::X).unwrap();
        // Its left edge 5 mm beyond the table: 255 - 150, in steps of 2.5.
        assert_eq!(t, 105.0);
        // To the left there is no room for it before the frame.
        assert_eq!(
            room.along(rect(60.0, 150.0, 160.0, 40.0), -DVec2::X),
            Some(25.0)
        );
        assert_eq!(room.along(rect(60.0, 150.0, 180.0, 40.0), -DVec2::X), None);
    }

    #[test]
    fn several_views_move_as_one() {
        let room = Room::on(&a3(), Vec::new());
        let family = [
            rect(0.0, 100.0, 100.0, 60.0),
            rect(120.0, 100.0, 40.0, 60.0),
        ];
        let by = room.nearest(&family).unwrap();
        assert_eq!(by, DVec2::new(25.0, 0.0));
        // The room inside the frame of an A3 sheet.
        assert_eq!(room.size(), DVec2::new(380.0, 267.0));
        assert_eq!(room.nearest(&[rect(0.0, 0.0, 381.0, 50.0)]), None);
        assert!(room.nearest(&[rect(0.0, 0.0, 380.0, 150.0)]).is_some());
    }
}
