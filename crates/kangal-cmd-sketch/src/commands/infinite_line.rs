// SPDX-License-Identifier: AGPL-3.0-or-later
//! Infinite Line and Bisecting Line (the Line family,
//! docs/design/sketch-infinite-line.md).
//!
//! - **Infinite Line**: its Sketch tools row offers Horizontal, Vertical or
//!   Through Two Points. Horizontal and Vertical take one click (the point
//!   the line passes through) and get a Horizontal or Vertical constraint;
//!   Through Two Points takes two. The value fields H and V place the
//!   point; a point the click snapped to gets a point-on-line coincidence.
//! - **Bisecting Line**: click two lines. The infinite line through their
//!   crossing that halves the angle between the clicked sides; two parallel
//!   lines give the line midway between them.
//!
//! An infinite line is a line element marked infinite: no end points, never
//! part of a profile.
use super::modify::element_at;
use super::sketch_tools::{point_at, typed_value, H, V};
use crate::command::{Command, Cx, Field, FieldValue, Flow, LiveField, Request, ToolSettings};
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, SketchEntity};
use glam::DVec2;

const KIND: &str = "il_kind";
/// The options of the `KIND` row (Sketch tools buttons).
const KINDS: [&str; 3] = ["il_horizontal", "il_vertical", "il_two_points"];

fn role(cx: &Cx) -> ElementRole {
    match cx.element_mode {
        ElementRole::Axis => ElementRole::Standard,
        role => role,
    }
}

pub struct InfiniteLine {
    /// 0 horizontal, 1 vertical, 2 through two points.
    kind: usize,
    /// Through two points: the first point and what it snapped to.
    first: Option<(DVec2, Option<Ref>)>,
    cursor: DVec2,
    /// Typed H, V for the point being defined.
    locks: Vec<(&'static str, f64)>,
}

impl InfiniteLine {
    pub fn new(kind: usize) -> Self {
        InfiniteLine {
            kind: kind.min(KINDS.len() - 1),
            first: None,
            cursor: DVec2::ZERO,
            locks: Vec::new(),
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    fn resolve(&self, p: DVec2) -> DVec2 {
        DVec2::new(self.lock(H).unwrap_or(p.x), self.lock(V).unwrap_or(p.y))
    }

    /// The direction of the line for its last point `p`.
    fn direction(&self, p: DVec2) -> Option<DVec2> {
        match self.kind {
            0 => Some(DVec2::X),
            1 => Some(DVec2::Y),
            _ => (p - self.first?.0).try_normalize(),
        }
    }

    fn commit(&mut self, cx: &mut Cx, p: DVec2, snap: Option<Ref>) -> Flow {
        self.locks.clear();
        if self.kind == 2 && self.first.is_none() {
            self.first = Some((p, snap));
            return Flow::Continue;
        }
        let Some(dir) = self.direction(p) else {
            return Flow::Continue;
        };
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        let role = role(cx);
        let through = self.first.map_or(p, |f| f.0);
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let Some(line) = s.add_infinite(through, dir) else {
                return Flow::Finish;
            };
            s.set_role(line, role);
            let mut kinds = Vec::new();
            match self.kind {
                0 => kinds.push(ConstraintKind::Horizontal {
                    line: Ref::curve(line),
                }),
                1 => kinds.push(ConstraintKind::Vertical {
                    line: Ref::curve(line),
                }),
                _ => {}
            }
            let snaps = [self.first.and_then(|f| f.1), snap];
            for target in snaps.into_iter().flatten() {
                kinds.push(ConstraintKind::Coincident {
                    a: target,
                    b: Ref::curve(line),
                });
            }
            for kind in kinds {
                crate::auto_constraint::add(s, kind);
            }
        }
        cx.selection.clear();
        Flow::Finish
    }
}

impl Command for InfiniteLine {
    fn id(&self) -> &'static str {
        "line_infinite"
    }

    fn prompt(&self) -> &'static str {
        match (self.kind, self.first) {
            (2, Some(_)) => "prompt_infinite_second",
            (2, None) => "prompt_infinite_first",
            _ => "prompt_infinite_point",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn settings(&self) -> ToolSettings {
        ToolSettings {
            rows: vec![Field {
                key: KIND,
                value: FieldValue::Choice {
                    options: &KINDS,
                    selected: self.kind,
                },
            }],
            more: Vec::new(),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) if selected < KINDS.len() => {
                self.kind = selected;
                if selected != 2 {
                    self.first = None;
                }
                true
            }
            _ => false,
        }
    }

    fn remember(&self, memory: &mut crate::command::ToolMemory) {
        memory.infinite_line_kind = self.kind;
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.cursor = p;
        let q = self.resolve(p);
        let snap = if q == p {
            cx.snapped
                .or_else(|| point_at(cx, q, self.lock(H).is_some() && self.lock(V).is_some()))
        } else {
            None
        };
        self.commit(cx, q, snap)
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let p = self.resolve(self.cursor);
        let through = self.first.map_or(p, |f| f.0);
        self.direction(p)
            .and_then(|d| crate::sketch::infinite_line(through, d))
            .into_iter()
            .collect()
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let p = self.resolve(self.cursor);
        [(H, p.x), (V, p.y)]
            .into_iter()
            .map(|(key, v)| LiveField {
                key,
                value: FieldValue::Length(v),
                locked: self.lock(key).is_some(),
            })
            .collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        let key = match key {
            H => H,
            V => V,
            _ => return Flow::Continue,
        };
        self.locks.retain(|l| l.0 != key);
        if let Some(v) = typed_value(value, true) {
            self.locks.push((key, v));
        }
        // One coordinate places a horizontal (V) or vertical (H) line.
        let enough = match self.kind {
            0 => self.lock(V).is_some(),
            1 => self.lock(H).is_some(),
            _ => self.lock(H).is_some() && self.lock(V).is_some(),
        };
        if enough && !cx.live_hold {
            let p = self.resolve(self.cursor);
            return self.commit(cx, p, None);
        }
        Flow::Continue
    }
}

/// The bisecting line of lines `l1`, `l2` clicked at `c1`, `c2`: a point it
/// passes through and its direction. Crossing lines: through the crossing,
/// halving the angle between the sides that hold the clicks. Parallel
/// lines: midway between them, along them.
pub fn bisector(
    l1: (DVec2, DVec2),
    c1: DVec2,
    l2: (DVec2, DVec2),
    c2: DVec2,
) -> Option<(DVec2, DVec2)> {
    let (d1, d2) = (
        (l1.1 - l1.0).try_normalize()?,
        (l2.1 - l2.0).try_normalize()?,
    );
    let cross = d1.perp_dot(d2);
    if cross.abs() <= 1.0e-9 {
        // Parallel: the foot of l2's point on l1, then halfway.
        let foot = l1.0 + d1 * (l2.0 - l1.0).dot(d1);
        return Some(((foot + l2.0) / 2.0, d1));
    }
    let t = (l2.0 - l1.0).perp_dot(d2) / cross;
    let x = l1.0 + d1 * t;
    // Each side points from the crossing to its click (a click on the
    // crossing takes the line's own direction).
    let side = |d: DVec2, c: DVec2| if (c - x).dot(d) < 0.0 { -d } else { d };
    let (u, v) = (side(d1, c1), side(d2, c2));
    let dir = (u + v).try_normalize().unwrap_or(u.perp());
    Some((x, dir))
}

#[derive(Default)]
pub struct Bisecting {
    first: Option<(ElementId, DVec2)>,
}

impl Command for Bisecting {
    fn id(&self) -> &'static str {
        "line_bisecting"
    }

    fn prompt(&self) -> &'static str {
        if self.first.is_some() {
            "prompt_bisecting_second"
        } else {
            "prompt_bisecting_first"
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        let Some(id) = element_at(cx, p) else {
            return Flow::Continue;
        };
        let line_of = |cx: &Cx, id: ElementId| match cx.doc.sketch(sketch_id)?.element(id)?.curve {
            SketchEntity::Line { a, b } => Some((a, b)),
            _ => None,
        };
        let Some(l2) = line_of(cx, id) else {
            return Flow::Continue;
        };
        let Some((first, c1)) = self.first else {
            self.first = Some((id, p));
            return Flow::Continue;
        };
        if first == id {
            return Flow::Continue;
        }
        let Some(l1) = line_of(cx, first) else {
            self.first = None;
            return Flow::Continue;
        };
        let Some((through, dir)) = bisector(l1, c1, l2, p) else {
            return Flow::Continue;
        };
        let role = role(cx);
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            if let Some(line) = s.add_infinite(through, dir) {
                s.set_role(line, role);
            }
        }
        cx.selection.clear();
        Flow::Finish
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn the_bisector_halves_the_clicked_sides() {
        // The x axis and the line at 60 degrees through (10, 0).
        let l1 = (v(0.0, 0.0), v(20.0, 0.0));
        let l2 = (v(10.0, 0.0), v(15.0, 75.0_f64.sqrt()));
        let (x, d) = bisector(l1, v(18.0, 0.0), l2, v(14.0, 7.0)).unwrap();
        assert!(x.distance(v(10.0, 0.0)) < 1e-12);
        assert!((d.to_angle() - 30f64.to_radians()).abs() < 1e-12, "{d}");
        // The other side of the first line: the bisector at 120 degrees.
        let (_, d) = bisector(l1, v(2.0, 0.0), l2, v(14.0, 7.0)).unwrap();
        assert!((d.to_angle() - 120f64.to_radians()).abs() < 1e-12, "{d}");
        // Parallel lines: midway.
        let (x, d) = bisector(l1, v(1.0, 0.0), (v(0.0, 8.0), v(5.0, 8.0)), v(1.0, 8.0)).unwrap();
        assert!((x.y - 4.0).abs() < 1e-12 && d.y.abs() < 1e-12);
    }
}
