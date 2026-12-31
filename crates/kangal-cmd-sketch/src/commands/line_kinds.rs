// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bi-Tangent Line and Line Normal To Curve (the Line family).
//!
//! - **Bi-Tangent Line**: click two circles, arcs or ellipses near where the
//!   line should touch them. The line runs between the two tangency points,
//!   each end on its curve, the line tangent to both. The clicks choose
//!   among the (up to four) common tangents. Found by the solver on a
//!   scratch sketch holding the two curves fixed, so nothing drawn moves.
//! - **Line Normal To Curve**: click (or snap) the start point, then the
//!   curve: the line ends at the foot of the perpendicular on the curve
//!   nearest the click. Constraints: its end on the curve, and
//!   Perpendicular to a line, or through the centre of a circle or arc.
//!   Started on a line, circle or arc, it can also leave that: a click on
//!   empty space or a typed length then ends it, normal to where it began.
//!
//! A click on empty space, or on an element the tool cannot use, does
//! nothing; two curves with no common tangent near the clicks leave the
//! tool waiting for a new first curve, its prompt saying so.
use super::modify::element_at;
use super::sketch_tools::{typed_value, LENGTH};
use crate::command::{Command, Cx, FieldValue, Flow, LiveField, Request};
use crate::constrain::{on_current_branch, solve};
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;

/// The role a new line gets (an axis-mode click still draws a standard line).
fn role(cx: &Cx) -> ElementRole {
    match cx.element_mode {
        ElementRole::Axis => ElementRole::Standard,
        role => role,
    }
}

fn round(curve: &SketchEntity) -> bool {
    matches!(
        curve,
        SketchEntity::Circle { .. } | SketchEntity::Arc { .. } | SketchEntity::Ellipse { .. }
    )
}

/// The constraints of a bi-tangent line `line` to curves `a`, `b`: each end
/// on its curve, the line tangent to both.
fn bitangent_constraints(line: ElementId, a: ElementId, b: ElementId) -> [ConstraintKind; 4] {
    [
        ConstraintKind::Coincident {
            a: Ref::start(line),
            b: Ref::curve(a),
        },
        ConstraintKind::Coincident {
            a: Ref::end(line),
            b: Ref::curve(b),
        },
        ConstraintKind::Tangent {
            a: Ref::curve(line),
            b: Ref::curve(a),
            side: 1,
        },
        ConstraintKind::Tangent {
            a: Ref::curve(line),
            b: Ref::curve(b),
            side: 1,
        },
    ]
}

/// The line tangent to the curves of `picks` near the clicks: its two
/// tangency points; `None` when the solver finds none.
pub fn bitangent(sketch: &Sketch, picks: [(ElementId, DVec2); 2]) -> Option<(DVec2, DVec2)> {
    let near = |(id, p): (ElementId, DVec2)| -> Option<DVec2> {
        Some(geom2::nearest_point(&sketch.element(id)?.curve, p))
    };
    let (a, b) = (near(picks[0])?, near(picks[1])?);
    if a.distance(b) <= 1.0e-9 {
        return None;
    }
    let mut scratch = sketch.clone();
    scratch.constraints.clear();
    scratch
        .elements
        .retain(|e| picks.iter().any(|(id, _)| *id == e.id));
    for (id, _) in picks {
        let kind = on_current_branch(
            &scratch,
            ConstraintKind::Fix {
                geom: Ref::curve(id),
                values: Vec::new(),
            },
        );
        scratch.constrain(kind);
    }
    let line = scratch.add(SketchEntity::Line { a, b });
    for kind in bitangent_constraints(line, picks[0].0, picks[1].0) {
        let kind = on_current_branch(&scratch, kind);
        scratch.constrain(kind);
    }
    if solve(&mut scratch, &[]).status == Status::Inconsistent {
        return None;
    }
    match scratch.element(line)?.curve {
        SketchEntity::Line { a, b } if a.distance(b) > 1.0e-9 => Some((a, b)),
        _ => None,
    }
}

#[derive(Default)]
pub struct BiTangent {
    first: Option<(ElementId, DVec2)>,
    failed: bool,
}

impl Command for BiTangent {
    fn id(&self) -> &'static str {
        "line_bitangent"
    }

    fn prompt(&self) -> &'static str {
        match (self.first, self.failed) {
            (Some(_), _) => "prompt_bitangent_second",
            (None, true) => "prompt_bitangent_none",
            (None, false) => "prompt_bitangent_first",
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
        let usable = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| s.element(id))
            .is_some_and(|e| round(&e.curve));
        if !usable || self.first.is_some_and(|f| f.0 == id) {
            return Flow::Continue;
        }
        let Some(first) = self.first else {
            self.first = Some((id, p));
            self.failed = false;
            return Flow::Continue;
        };
        self.first = None;
        let Some((a, b)) = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| bitangent(s, [first, (id, p)]))
        else {
            self.failed = true;
            return Flow::Continue;
        };
        let role = role(cx);
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let line = s.add(SketchEntity::Line { a, b });
            s.set_role(line, role);
            for kind in bitangent_constraints(line, first.0, id) {
                let kind = on_current_branch(s, kind);
                s.constrain(kind);
            }
        }
        cx.selection.clear();
        Flow::Finish
    }
}

/// The foot of the perpendicular from `from` on `curve` nearest `click`,
/// and the constraint that keeps the line normal there.
fn normal_foot(curve: &SketchEntity, from: DVec2, click: DVec2) -> Option<DVec2> {
    match *curve {
        SketchEntity::Line { a, b } => {
            let d = (b - a).try_normalize()?;
            Some(a + d * (from - a).dot(d))
        }
        SketchEntity::Circle { center, radius } => {
            let d = (from - center)
                .try_normalize()
                .or((click - center).try_normalize())?;
            // The side of the circle the click is on.
            let s = if (click - center).dot(d) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            Some(center + d * radius * s)
        }
        SketchEntity::Arc { center, start, .. } => {
            let r = start.distance(center);
            let d = (from - center).try_normalize()?;
            let s = if (click - center).dot(d) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let q = center + d * r * s;
            geom2::contains(curve, q).then_some(q)
        }
        _ => None,
    }
}

/// The direction square to a line, circle or arc at `p` on it.
fn normal_at(curve: &SketchEntity, p: DVec2) -> Option<DVec2> {
    match *curve {
        SketchEntity::Line { a, b } => (b - a).perp().try_normalize(),
        SketchEntity::Circle { center, .. } | SketchEntity::Arc { center, .. } => {
            (p - center).try_normalize()
        }
        _ => None,
    }
}

/// What keeps `line` normal to the curve `on`.
fn normal_constraint(curve: &SketchEntity, on: ElementId, line: ElementId) -> ConstraintKind {
    match curve {
        SketchEntity::Line { .. } => ConstraintKind::Perpendicular {
            a: Ref::curve(on),
            b: Ref::curve(line),
            ccw: true,
        },
        _ => ConstraintKind::Coincident {
            a: Ref::center(on),
            b: Ref::curve(line),
        },
    }
}

#[derive(Default)]
pub struct NormalLine {
    /// The start point, and the sketch point it snapped to.
    from: Option<(DVec2, Option<Ref>)>,
    /// The curve it starts on and the normal there.
    leaves: Option<(ElementId, DVec2)>,
    length: Option<f64>,
    cursor: DVec2,
}

impl NormalLine {
    /// The end of a line leaving the curve it starts on, for the cursor at
    /// `p`: across from it, or at the typed length to its side.
    fn away(&self, p: DVec2) -> Option<DVec2> {
        let ((from, _), (_, normal)) = (self.from?, self.leaves?);
        let along = (p - from).dot(normal);
        let along = match self.length {
            Some(l) if along < 0.0 => -l,
            Some(l) => l,
            None => along,
        };
        (along.abs() > 1.0e-9).then_some(from + normal * along)
    }

    /// Draws the line leaving its curve.
    fn leave(&self, cx: &mut Cx, p: DVec2) -> Flow {
        let (Some(end), Some((from, snap)), Some((on, _)), Some(sketch_id)) =
            (self.away(p), self.from, self.leaves, cx.active_sketch)
        else {
            return Flow::Continue;
        };
        let role = role(cx);
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let Some(curve) = s.element(on).map(|e| e.curve.clone()) else {
                return Flow::Finish;
            };
            let line = s.add(SketchEntity::Line { a: from, b: end });
            s.set_role(line, role);
            crate::auto_constraint::add(
                s,
                ConstraintKind::Coincident {
                    a: Ref::start(line),
                    b: snap.unwrap_or(Ref::curve(on)),
                },
            );
            crate::auto_constraint::add(s, normal_constraint(&curve, on, line));
            if let Some(value) = self.length {
                let line = Ref::curve(line);
                s.constrain(ConstraintKind::Length { line, value });
            }
        }
        cx.selection.clear();
        Flow::Finish
    }
}

impl Command for NormalLine {
    fn id(&self) -> &'static str {
        "line_normal"
    }

    fn prompt(&self) -> &'static str {
        if self.leaves.is_some() {
            "prompt_normal_leave"
        } else if self.from.is_some() {
            "prompt_normal_curve"
        } else {
            "prompt_normal_start"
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
        self.cursor = p;
        let Some((from, snap)) = self.from else {
            let on = element_at(cx, p).and_then(|id| {
                let s = cx.doc.sketch(sketch_id)?;
                let curve = &s.element(id)?.curve;
                let q = geom2::nearest_point(curve, p);
                Some((id, q, normal_at(curve, q)?))
            });
            // A point on the curve is one to start from as it is.
            let point = cx.snapped.filter(|r| {
                let s = cx.doc.sketch(sketch_id);
                s.is_some_and(|s| !crate::auto_constraint::is_curve(s, r))
            });
            self.from = Some(match on {
                Some((_, q, _)) if point.is_none() => (q, None),
                _ => (p, cx.snapped),
            });
            self.leaves = on.map(|(id, _, normal)| (id, normal));
            return Flow::Continue;
        };
        let Some(id) = element_at(cx, p).filter(|id| self.leaves.is_none_or(|l| l.0 != *id)) else {
            return self.leave(cx, p);
        };
        let Some(curve) = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| s.element(id))
            .map(|e| e.curve.clone())
        else {
            return Flow::Continue;
        };
        let Some(foot) = normal_foot(&curve, from, p) else {
            return Flow::Continue;
        };
        if foot.distance(from) <= 1.0e-9 {
            return Flow::Continue;
        }
        let role = role(cx);
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let line = s.add(SketchEntity::Line { a: from, b: foot });
            s.set_role(line, role);
            if let Some(target) = snap {
                crate::auto_constraint::add(
                    s,
                    ConstraintKind::Coincident {
                        a: Ref::start(line),
                        b: target,
                    },
                );
            }
            // Begun on a curve, it stays on that.
            let start = self.leaves.filter(|_| snap.is_none());
            if let Some((on, _)) = start {
                crate::auto_constraint::add(
                    s,
                    ConstraintKind::Coincident {
                        a: Ref::start(line),
                        b: Ref::curve(on),
                    },
                );
            }
            let mut kinds = vec![ConstraintKind::Coincident {
                a: Ref::end(line),
                b: Ref::curve(id),
            }];
            kinds.push(normal_constraint(&curve, id, line));
            for kind in kinds {
                crate::auto_constraint::add(s, kind);
            }
        }
        cx.selection.clear();
        Flow::Finish
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        match (self.from, self.away(self.cursor)) {
            (Some((a, _)), Some(b)) => vec![SketchEntity::Line { a, b }],
            _ => Vec::new(),
        }
    }

    fn live_fields(&self) -> Vec<LiveField> {
        if self.leaves.is_none() {
            return Vec::new();
        }
        let (from, _) = self.from.unwrap_or_default();
        let length = self.away(self.cursor).map_or(0.0, |p| p.distance(from));
        vec![LiveField {
            key: LENGTH,
            value: FieldValue::Length(length),
            locked: self.length.is_some(),
        }]
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        if key != LENGTH || self.leaves.is_none() {
            return Flow::Continue;
        }
        self.length = typed_value(value, false);
        if self.length.is_some() && !cx.live_hold {
            return self.leave(cx, self.cursor);
        }
        Flow::Continue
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

    /// A belt over two pulleys: the outer tangent on the side clicked, and
    /// the crossed one when the clicks are on opposite sides.
    #[test]
    fn the_clicks_choose_the_common_tangent() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let a = s.add(SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 10.0,
        });
        let b = s.add(SketchEntity::Circle {
            center: v(50.0, 0.0),
            radius: 10.0,
        });
        let (p, q) = bitangent(&s, [(a, v(0.0, 12.0)), (b, v(50.0, 12.0))]).unwrap();
        assert!(p.distance(v(0.0, 10.0)) < 1e-7 && q.distance(v(50.0, 10.0)) < 1e-7);
        let (p, q) = bitangent(&s, [(a, v(2.0, 12.0)), (b, v(48.0, -12.0))]).unwrap();
        // Crossed: through the midpoint (25, 0), touching at angle acos(10/25).
        let mid = (p + q) / 2.0;
        assert!(mid.distance(v(25.0, 0.0)) < 1e-6, "{p} {q}");
        assert!((p.length() - 10.0).abs() < 1e-7);
        assert!(p.y > 0.0 && q.y < 0.0);
    }

    #[test]
    fn the_foot_of_the_normal_is_on_the_curve() {
        let line = SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(10.0, 0.0),
        };
        assert_eq!(
            normal_foot(&line, v(3.0, 7.0), v(5.0, 0.0)),
            Some(v(3.0, 0.0))
        );
        let circle = SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 5.0,
        };
        let near = normal_foot(&circle, v(20.0, 0.0), v(5.0, 0.0)).unwrap();
        let far = normal_foot(&circle, v(20.0, 0.0), v(-5.0, 0.0)).unwrap();
        assert!(near.distance(v(5.0, 0.0)) < 1e-12 && far.distance(v(-5.0, 0.0)) < 1e-12);
    }
}
