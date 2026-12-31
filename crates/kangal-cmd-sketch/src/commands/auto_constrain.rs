// SPDX-License-Identifier: AGPL-3.0-or-later
//! Auto Constraint (Constraint group): finds the geometric
//! constraints a set of elements already has, within a tolerance, and adds
//! them: coincidences of ends that meet, concentricity of circles and arcs
//! that share a centre, Horizontal / Vertical for lines along the axes, and
//! tangency where a line and an arc (or two arcs) join smoothly.
//!
//! The dialog opens at once with its Elements box (the selection fills it)
//! and the Tolerance; OK adds the constraints in one undo step. An empty box
//! does nothing. Every constraint goes through `auto_constraint::add`, so
//! none makes the sketch over-constrained or inconsistent: one the others
//! imply already is left out.
//!
//! With Symmetry lines, elements that are mirror images about one of them
//! are made symmetric about it, before any dimension.
//!
//! With Reference elements (lines, the H or V axis) it dimensions too:
//! every point of the elements gets its distance from each
//! reference, Stacked (each from the reference) or Chained (each from the
//! point before it, for a reference along H or V), and every circle its
//! diameter, every arc its radius; dimensions the sketch implies already
//! are left out the same way (docs/design/sketch-inference.md §4).
use super::modify::ElementBox;
use crate::auto_constraint;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::sketch::{ConstraintKind, ElementId, Geom, Measure, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

const ELEMENTS: &str = "ac_elements";
const COUNT: &str = "ac_count";
const REFERENCES: &str = "ac_references";
const SYMMETRY: &str = "ac_symmetry";
const MODE: &str = "ac_mode";
const TOLERANCE: &str = "ac_tolerance";
const MODES: [&str; 2] = ["ac_chained", "ac_stacked"];

/// How the dimensions from a reference are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionMode {
    /// Each point from the one before it (nearest the reference first).
    Chained,
    /// Each point from the reference.
    Stacked,
}

/// The angle (radians) within which lines count as level and joints as
/// smooth: about 0.5°.
const ANGLE_TOL: f64 = 0.01;

pub struct AutoConstrain {
    elems: ElementBox,
    /// Lines and axes to dimension from (none: no dimensions).
    refs: Vec<Ref>,
    /// Lines and axes the elements may be symmetric about.
    axes: Vec<Ref>,
    /// Which box the next pick fills: 0 elements, 1 references, 2 symmetry
    /// lines.
    active: usize,
    mode: DimensionMode,
    tolerance: f64,
}

impl Default for AutoConstrain {
    fn default() -> Self {
        AutoConstrain {
            elems: ElementBox::default(),
            refs: Vec::new(),
            axes: Vec::new(),
            active: 0,
            mode: DimensionMode::Chained,
            tolerance: 0.1,
        }
    }
}

/// A reference's point and unit normal: a line of the sketch or an axis.
fn reference_frame(sketch: &Sketch, r: &Ref) -> Option<(DVec2, DVec2, Option<Measure>)> {
    let (a, b) = match r.geom {
        Geom::HAxis => (DVec2::ZERO, DVec2::X),
        Geom::VAxis => (DVec2::ZERO, DVec2::Y),
        Geom::Element(id) => match sketch.element(id)?.curve {
            SketchEntity::Line { a, b } => (a, b),
            _ => return None,
        },
        Geom::Origin => return None,
    };
    let u = (b - a).try_normalize()?;
    // Across a reference along H the points are measured vertically.
    let along = if u.y.abs() <= 1.0e-12 {
        Some(Measure::Vertical)
    } else if u.x.abs() <= 1.0e-12 {
        Some(Measure::Horizontal)
    } else {
        None
    };
    Some((a, u.perp(), along))
}

/// Adds the dimensions of elements `ids` from references `refs` (lines
/// or axes): point distances in `mode`, then circle diameters and arc
/// radii. Only what the sketch does not imply yet is added; returns how
/// many were.
pub fn auto_dimension(
    sketch: &mut Sketch,
    ids: &[ElementId],
    refs: &[Ref],
    mode: DimensionMode,
    tol: f64,
) -> usize {
    let tol = tol.max(1.0e-9);
    let elements: Vec<_> = ids
        .iter()
        .filter_map(|id| sketch.element(*id).cloned())
        .collect();
    // The points, each place once (joints are shared).
    let mut points: Vec<(Ref, DVec2)> = Vec::new();
    for e in &elements {
        for (r, p) in e.points() {
            if !points.iter().any(|(_, q)| q.distance(p) <= tol) {
                points.push((r, p));
            }
        }
    }
    let mut added = 0;
    let mut add = |sketch: &mut Sketch, kind: ConstraintKind| {
        let mut kind = kind;
        if kind.value().is_some() {
            let Some(now) = crate::constrain::measure(sketch, &kind) else {
                return;
            };
            kind.set_value(now.abs());
        }
        if auto_constraint::add(sketch, kind).is_some() {
            added += 1;
        }
    };
    for r in refs {
        let Some((origin, normal, along)) = reference_frame(sketch, r) else {
            continue;
        };
        // Points on the reference lie on it.
        for (p, at) in &points {
            if (*at - origin).dot(normal).abs() <= tol && p.part != Part::Center {
                add(sketch, ConstraintKind::Coincident { a: *p, b: *r });
            }
        }
        // Each side of the reference on its own, nearest first.
        for side in [1.0, -1.0] {
            let mut row: Vec<(f64, Ref)> = points
                .iter()
                .map(|(pr, p)| (side * (*p - origin).dot(normal), *pr))
                .filter(|(d, _)| *d > tol)
                .collect();
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            // The last point of the level before (chained mode).
            let mut before: Option<(f64, Ref)> = None;
            let mut level: Option<(f64, Ref)> = None;
            for (d, p) in row {
                if level.is_none_or(|(l, _)| d - l > tol) {
                    before = level;
                    level = Some((d, p));
                }
                let kind = match (mode, along, before) {
                    (DimensionMode::Chained, Some(dir), Some((_, q))) => {
                        ConstraintKind::DirectedDistance {
                            a: p,
                            b: q,
                            value: 0.0,
                            side: 1,
                            dir,
                        }
                    }
                    _ => ConstraintKind::Distance {
                        a: p,
                        b: *r,
                        value: 0.0,
                        side: 1,
                    },
                };
                add(sketch, kind);
            }
        }
    }
    for e in &elements {
        let r = Ref::curve(e.id);
        match e.curve {
            SketchEntity::Circle { .. } => add(
                sketch,
                ConstraintKind::Diameter {
                    circle: r,
                    value: 0.0,
                },
            ),
            SketchEntity::Arc { .. } => add(
                sketch,
                ConstraintKind::Radius {
                    circle: r,
                    value: 0.0,
                },
            ),
            _ => {}
        }
    }
    added
}

/// Are `f` and `g` mirror images about the line through `origin` with the
/// unit normal `normal`?
fn mirrored(f: &SketchEntity, g: &SketchEntity, origin: DVec2, normal: DVec2, tol: f64) -> bool {
    let image = |p: DVec2| p - normal * (2.0 * (p - origin).dot(normal));
    let near = |p: DVec2, q: DVec2| image(p).distance(q) <= tol;
    use SketchEntity::{Arc, Circle, Line, Point};
    match (f, g) {
        (Point { p }, Point { p: q }) => near(*p, *q),
        (Line { a, b }, Line { a: c, b: d }) => {
            (near(*a, *c) && near(*b, *d)) || (near(*a, *d) && near(*b, *c))
        }
        (
            Circle { center, radius },
            Circle {
                center: c,
                radius: r,
            },
        ) => near(*center, *c) && (radius - r).abs() <= tol,
        // Mirrored, an arc runs the other way.
        (
            Arc { center, start, end },
            Arc {
                center: c,
                start: s,
                end: e,
            },
        ) => near(*center, *c) && near(*start, *e) && near(*end, *s),
        _ => false,
    }
}

/// Makes the elements `ids` that are mirror images about one of `axes`
/// symmetric to each other; returns how many constraints that took.
pub fn auto_symmetric(sketch: &mut Sketch, ids: &[ElementId], axes: &[Ref], tol: f64) -> usize {
    let tol = tol.max(1.0e-9);
    let mut added = 0;
    for axis in axes {
        let Some((origin, normal, _)) = reference_frame(sketch, axis) else {
            continue;
        };
        let elements: Vec<_> = (ids.iter())
            .filter(|id| axis.element() != Some(**id))
            .filter_map(|id| sketch.element(*id).cloned())
            .collect();
        for (i, e) in elements.iter().enumerate() {
            // Itself its own image: nothing to tie it to.
            let other = |f: &&crate::sketch::Element| {
                mirrored(&e.curve, &f.curve, origin, normal, tol)
                    && !mirrored(&e.curve, &e.curve, origin, normal, tol)
            };
            let Some(f) = elements[i + 1..].iter().find(other) else {
                continue;
            };
            let whole = match e.curve {
                SketchEntity::Point { .. } => Ref::start,
                _ => Ref::curve,
            };
            let kind = ConstraintKind::Symmetric {
                a: whole(e.id),
                b: whole(f.id),
                axis: *axis,
                ccw: true,
            };
            added += usize::from(auto_constraint::add(sketch, kind).is_some());
        }
    }
    added
}

/// The unit tangent of a line or an arc at its point `at` (pointing along
/// the curve's direction of storage), if it has one.
fn tangent(curve: &SketchEntity, at: DVec2) -> Option<DVec2> {
    match curve {
        SketchEntity::Line { a, b } => (*b - *a).try_normalize(),
        SketchEntity::Arc { center, .. } => (at - *center).perp().try_normalize(),
        _ => None,
    }
}

/// Adds to `sketch` the constraints elements `ids` have within `tol`;
/// returns how many were added.
pub fn auto_constrain(sketch: &mut Sketch, ids: &[ElementId], tol: f64) -> usize {
    let tol = tol.max(1.0e-9);
    let elements: Vec<_> = ids
        .iter()
        .filter_map(|id| sketch.element(*id).cloned())
        .collect();
    let mut wanted: Vec<ConstraintKind> = Vec::new();
    // Lines along the axes.
    for e in &elements {
        if let SketchEntity::Line { a, b } = e.curve {
            let d = b - a;
            let line = Ref::curve(e.id);
            if d.length() > tol && d.y.abs() <= ANGLE_TOL * d.length() {
                wanted.push(ConstraintKind::Horizontal { line });
            } else if d.length() > tol && d.x.abs() <= ANGLE_TOL * d.length() {
                wanted.push(ConstraintKind::Vertical { line });
            }
        }
    }
    // Ends that meet, centres that coincide, smooth joints.
    for (i, e) in elements.iter().enumerate() {
        for f in &elements[i + 1..] {
            for (ra, pa) in e.points() {
                for (rb, pb) in f.points() {
                    if pa.distance(pb) > tol {
                        continue;
                    }
                    let centres = ra.part == Part::Center && rb.part == Part::Center;
                    if centres {
                        wanted.push(ConstraintKind::Concentric {
                            a: Ref::curve(e.id),
                            b: Ref::curve(f.id),
                        });
                        continue;
                    }
                    if ra.part == Part::Center || rb.part == Part::Center {
                        continue;
                    }
                    wanted.push(ConstraintKind::Coincident { a: ra, b: rb });
                    let arc = |c: &SketchEntity| matches!(c, SketchEntity::Arc { .. });
                    if arc(&e.curve) || arc(&f.curve) {
                        if let (Some(u), Some(v)) = (tangent(&e.curve, pa), tangent(&f.curve, pb)) {
                            if u.perp_dot(v).abs() <= ANGLE_TOL {
                                wanted.push(ConstraintKind::Tangent {
                                    a: Ref::curve(e.id),
                                    b: Ref::curve(f.id),
                                    side: 1,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    wanted
        .into_iter()
        .filter_map(|kind| auto_constraint::add(sketch, kind))
        .count()
}

impl Command for AutoConstrain {
    fn id(&self) -> &'static str {
        "auto_constraint"
    }

    fn prompt(&self) -> &'static str {
        "prompt_auto_constraint"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            point: false,
            dialog: true,
        }
    }

    /// The session offers the selection to `pick` right after, which
    /// fills the box.
    fn begin(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            self.elems.slot(ELEMENTS, self.active == 0),
            self.elems.count(COUNT),
            Field {
                key: REFERENCES,
                value: FieldValue::Slot {
                    filled: self.refs.first().map(|r| Pick::Sketch(*r)),
                    active: self.active == 1,
                },
            },
            Field {
                key: SYMMETRY,
                value: FieldValue::Slot {
                    filled: self.axes.first().map(|r| Pick::Sketch(*r)),
                    active: self.active == 2,
                },
            },
            Field {
                key: MODE,
                value: FieldValue::Choice {
                    options: &MODES,
                    selected: usize::from(self.mode == DimensionMode::Stacked),
                },
            },
            Field {
                key: TOLERANCE,
                value: FieldValue::Length(self.tolerance),
            },
        ]
    }

    fn field_enabled(&self, key: &str) -> bool {
        // The mode says how dimensions are laid out: only with references.
        key != MODE || !self.refs.is_empty()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (ELEMENTS, FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.elems.ids.clear();
                }
                self.active = 0;
            }
            (REFERENCES, FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.refs.clear();
                }
                self.active = 1;
            }
            (SYMMETRY, FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.axes.clear();
                }
                self.active = 2;
            }
            (MODE, FieldValue::Choice { selected, .. }) if selected < MODES.len() => {
                self.mode = if selected == 1 {
                    DimensionMode::Stacked
                } else {
                    DimensionMode::Chained
                };
            }
            (TOLERANCE, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => {
                self.tolerance = v;
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let ours = |s: &crate::doc::FeatureId| Some(*s) == cx.active_sketch;
        if self.active > 0 {
            // A line of the sketch or an axis; a second pick takes it out.
            let r = match item {
                SelItem::Element { sketch, id } if ours(sketch) => {
                    let line = cx
                        .active_sketch
                        .and_then(|s| cx.doc.sketch(s))
                        .and_then(|s| s.element(*id))
                        .is_some_and(|e| matches!(e.curve, SketchEntity::Line { .. }));
                    line.then_some(Ref::curve(*id))
                }
                SelItem::Point { sketch, at } if ours(sketch) => {
                    matches!(at.geom, Geom::HAxis | Geom::VAxis).then_some(*at)
                }
                _ => None,
            };
            if let Some(r) = r {
                let list = match self.active {
                    1 => &mut self.refs,
                    _ => &mut self.axes,
                };
                match list.iter().position(|x| *x == r) {
                    Some(i) => {
                        list.remove(i);
                    }
                    None => list.push(r),
                }
            }
            return Flow::Continue;
        }
        if matches!(item, SelItem::Element { sketch, .. } if ours(sketch)) {
            self.elems.pick(item);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(sketch_id) = cx.active_sketch else {
            return Ok(Flow::Finish);
        };
        if self.elems.ids.is_empty() {
            return Ok(Flow::Finish);
        }
        let mut trial = match cx.doc.sketch(sketch_id) {
            Some(s) => s.clone(),
            None => return Ok(Flow::Finish),
        };
        let made = auto_constrain(&mut trial, &self.elems.ids, self.tolerance)
            + auto_symmetric(&mut trial, &self.elems.ids, &self.axes, self.tolerance)
            + auto_dimension(
                &mut trial,
                &self.elems.ids,
                &self.refs,
                self.mode,
                self.tolerance,
            );
        if made > 0 {
            cx.doc.checkpoint();
            if let Some(s) = cx.doc.sketch_mut(sketch_id) {
                *s = trial;
            }
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::Support;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    /// An imported-looking outline (no constraints): a slot of two lines and
    /// two half circles, ends a hair apart, plus a hole at one arc's centre.
    #[test]
    fn an_unconstrained_slot_gets_its_joints_axes_and_centres() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let bottom = s.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(40.0, 0.0),
        });
        let right = s.add(SketchEntity::Arc {
            center: v(40.0, 10.0),
            start: v(40.0, 0.0),
            end: v(40.0, 20.0),
        });
        let top = s.add(SketchEntity::Line {
            a: v(40.0, 20.0),
            b: v(0.0, 20.001),
        });
        let left = s.add(SketchEntity::Arc {
            center: v(0.0, 10.0),
            start: v(0.0, 20.0),
            end: v(0.0, 0.0),
        });
        let hole = s.add(SketchEntity::Circle {
            center: v(40.0, 10.0),
            radius: 4.0,
        });
        let ids = [bottom, right, top, left, hole];
        let n = auto_constrain(&mut s, &ids, 0.01);
        let count = |f: &dyn Fn(&ConstraintKind) -> bool| {
            s.constraints.iter().filter(|c| f(&c.kind)).count()
        };
        assert_eq!(
            count(&|k| matches!(k, ConstraintKind::Coincident { .. })),
            4
        );
        assert_eq!(
            count(&|k| matches!(k, ConstraintKind::Concentric { .. })),
            1
        );
        assert!(count(&|k| matches!(k, ConstraintKind::Tangent { .. })) >= 3);
        assert!(count(&|k| matches!(k, ConstraintKind::Horizontal { .. })) >= 1);
        assert_eq!(n, s.constraints.len());
        // Nothing the solver finds redundant or conflicting.
        let solved = crate::constrain::solve(&mut s, &[]);
        assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
        // Run again: everything is there already.
        assert_eq!(auto_constrain(&mut s, &ids, 0.01), 0);
    }
}
