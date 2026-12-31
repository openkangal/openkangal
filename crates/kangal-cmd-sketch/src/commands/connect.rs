// SPDX-License-Identifier: AGPL-3.0-or-later
//! Connect (Sketcher): click two curves near the ends to join;
//! a new curve runs from the first end to the second.
//!
//! - **Arc**: two arcs that go on smoothly from the first curve into each
//!   other and into the second (`biarc`), or one where one does it.
//!   Constraints: the ends and the joint coincident, tangent at each of them.
//!   On request one arc that is tangent to the first curve only (an arc has one
//!   freedom fewer than a tangency at both ends needs).
//! - **Spline** with Point continuity: a spline from end to end, its ends
//!   coincident with the curves'. With Tangency continuity it also
//!   continues both curves smoothly (each spline end tangent to its curve),
//!   with Curvature continuity in their curvature as well; the constraints
//!   keep that when the curves move. A tension other than 1 holds it to the
//!   curve longer or less long.
//!
//! Only open curves have ends: lines, arcs, splines and elliptic arcs. A
//! click on anything else does nothing.
use super::biarc::{self, Biarc};
use super::modify::element_at;
use crate::auto_constraint;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, ToolSettings};
use crate::constrain::on_current_branch;
use crate::kernel::spline_shape::{natural_handle, SplineHandle, SplineShape};
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

const TYPE: &str = "connect_type";
const TYPES: [&str; 2] = ["connect_arc", "connect_spline"];
const ARC_ENDS: &str = "connect_arc_ends";
const ARC_ENDS_KINDS: [&str; 2] = ["connect_both_ends", "connect_first_end"];
const CONTINUITY: &str = "connect_continuity";
const CONTINUITIES: [&str; 3] = ["connect_point", "connect_tangency", "connect_curvature"];
const TENSIONS: [&str; 2] = ["connect_tension1", "connect_tension2"];
/// The tensions taken: what lies beyond makes loops or corners.
const TENSION: [f64; 2] = [0.05, 10.0];

/// The end of element `id` nearest `p` (its reference and place), if the
/// element has ends.
fn end_near(sketch: &Sketch, id: ElementId, p: DVec2) -> Option<(Ref, DVec2)> {
    let e = sketch.element(id)?;
    if e.infinite {
        return None;
    }
    let ends: Vec<(Ref, DVec2)> = match &e.curve {
        SketchEntity::Line { a, b } => vec![(Ref::start(id), *a), (Ref::end(id), *b)],
        SketchEntity::Arc { start, end, .. } => {
            vec![(Ref::start(id), *start), (Ref::end(id), *end)]
        }
        SketchEntity::Ellipse {
            arc: Some([s, t]), ..
        } => {
            vec![(Ref::start(id), *s), (Ref::end(id), *t)]
        }
        SketchEntity::Spline {
            points,
            closed: false,
            ..
        } if points.len() >= 2 => vec![
            (Ref::start(id), points[0]),
            (Ref::end(id), points[points.len() - 1]),
        ],
        _ => return None,
    };
    ends.into_iter()
        .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
}

/// The unit direction in which a curve goes on past its end `r`.
fn outward(curve: &SketchEntity, r: &Ref) -> Option<DVec2> {
    let d = crate::spline::travel(curve, r.part)?;
    Some(if r.part == Part::Start { -d } else { d })
}

/// The arc that leaves `p1` along `t` and ends at `p2`, stored
/// counter-clockwise, and whether it runs from `p2` (clockwise travel).
pub fn arc_from(p1: DVec2, t: DVec2, p2: DVec2) -> Option<(SketchEntity, bool)> {
    let n = t.perp();
    let w = p2 - p1;
    let across = w.dot(n);
    if across.abs() <= 1.0e-9 * w.length().max(1.0) {
        return None;
    }
    let r = w.length_squared() / (2.0 * across);
    let center = p1 + n * r;
    Some(if r > 0.0 {
        (
            SketchEntity::Arc {
                center,
                start: p1,
                end: p2,
            },
            false,
        )
    } else {
        (
            SketchEntity::Arc {
                center,
                start: p2,
                end: p1,
            },
            true,
        )
    })
}

pub struct Connect {
    spline: bool,
    /// The arc is tangent to the first curve only.
    first_only: bool,
    /// Why the second click was not taken.
    refusal: Option<&'static str>,
    /// Which of [`CONTINUITIES`].
    continuity: usize,
    tension: [f64; 2],
    first: Option<(ElementId, DVec2)>,
}

impl Default for Connect {
    fn default() -> Self {
        Connect {
            spline: false,
            first_only: false,
            refusal: None,
            continuity: 1,
            tension: [1.0; 2],
            first: None,
        }
    }
}

impl Connect {
    /// Joins end `e1` of element `id1` to end `e2` of `id2` in `s`; `None`
    /// when the ends make no connection of the chosen kind.
    fn join(
        &self,
        s: &mut Sketch,
        (id1, e1): (ElementId, (Ref, DVec2)),
        (id2, e2): (ElementId, (Ref, DVec2)),
        role: ElementRole,
    ) -> Option<()> {
        if e1.1.distance(e2.1) <= 1.0e-9 {
            return None;
        }
        let c1 = s.element(id1)?.curve.clone();
        let c2 = s.element(id2)?.curve.clone();
        let mut kinds = Vec::new();
        if self.spline {
            // Running from the first end into the second.
            let along = [outward(&c1, &e1.0)?, -outward(&c2, &e2.0)?];
            let smooth = self.continuity > 0;
            let points = vec![e1.1, e2.1];
            let mut shape = SplineShape::default();
            for k in 0..2 {
                // The spline takes the direction itself at tension 1.
                if smooth && (self.continuity == 2 || self.tension[k] != 1.0) {
                    let long = natural_handle(&points, false, k) * self.tension[k];
                    shape.handles.push(SplineHandle {
                        point: k as u32,
                        tip: points[k] + along[k] * long,
                        curvature: None,
                    });
                }
            }
            let id = s.add(SketchEntity::Spline {
                points,
                closed: false,
                start_tangent: smooth.then_some(along[0]),
                end_tangent: smooth.then_some(along[1]),
                shape,
            });
            s.set_role(id, role);
            kinds.push(ConstraintKind::Coincident {
                a: Ref::start(id),
                b: e1.0,
            });
            kinds.push(ConstraintKind::Coincident {
                a: Ref::end(id),
                b: e2.0,
            });
            for (end, other) in [(Ref::start(id), id1), (Ref::end(id), id2)] {
                let other = Ref::curve(other);
                match self.continuity {
                    0 => {}
                    1 => kinds.push(ConstraintKind::Tangent {
                        a: end,
                        b: other,
                        side: 1,
                    }),
                    _ => kinds.push(ConstraintKind::SameCurvature { end, other }),
                }
            }
        } else if !self.first_only {
            let along = [outward(&c1, &e1.0)?, -outward(&c2, &e2.0)?];
            self.arcs(s, [(id1, e1), (id2, e2)], along, role)?;
        } else {
            let t = outward(&c1, &e1.0)?;
            let (arc, reversed) = arc_from(e1.1, t, e2.1)?;
            let id = s.add(arc);
            s.set_role(id, role);
            let (at1, at2) = if reversed {
                (Ref::end(id), Ref::start(id))
            } else {
                (Ref::start(id), Ref::end(id))
            };
            kinds.push(ConstraintKind::Coincident { a: at1, b: e1.0 });
            kinds.push(ConstraintKind::Coincident { a: at2, b: e2.0 });
            kinds.push(ConstraintKind::Tangent {
                a: Ref::curve(id1),
                b: Ref::curve(id),
                side: 1,
            });
        }
        for kind in kinds {
            let kind = on_current_branch(s, kind);
            s.constrain(kind);
        }
        crate::spline::apply_tangents(s);
        Some(())
    }
}

impl Connect {
    /// The smooth join by arcs, from the first end along `along[0]` to the
    /// second, passed along `along[1]`.
    fn arcs(
        &self,
        s: &mut Sketch,
        ends: [(ElementId, (Ref, DVec2)); 2],
        along: [DVec2; 2],
        role: ElementRole,
    ) -> Option<()> {
        let [(id1, e1), (id2, e2)] = ends;
        let made = biarc::join([e1.1, e2.1], along)?;
        let mut place = |(arc, reversed): (SketchEntity, bool)| {
            let id = s.add(arc);
            s.set_role(id, role);
            match reversed {
                true => (id, Ref::end(id), Ref::start(id)),
                false => (id, Ref::start(id), Ref::end(id)),
            }
        };
        let (mut kinds, last) = match made {
            Biarc::One(arc) => {
                let (id, from, to) = place(arc);
                (vec![(from, e1.0, id1, id)], (to, e2.0, id, id2))
            }
            Biarc::Two(a, b) => {
                let (a, a_from, a_to) = place(a);
                let (b, b_from, b_to) = place(b);
                let joints = vec![(a_from, e1.0, id1, a), (a_to, b_from, a, b)];
                (joints, (b_to, e2.0, b, id2))
            }
        };
        kinds.push(last);
        for (at, on, ..) in &kinds {
            s.constrain(ConstraintKind::Coincident { a: *at, b: *on });
        }
        for (_, _, a, b) in kinds {
            // One arc has no freedom left for the second tangency: it is held
            // where the curves have one to give.
            let kind = ConstraintKind::Tangent {
                a: Ref::curve(a),
                b: Ref::curve(b),
                side: 1,
            };
            auto_constraint::add(s, kind);
        }
        Some(())
    }
}

impl Command for Connect {
    fn id(&self) -> &'static str {
        "sketch_connect"
    }

    fn prompt(&self) -> &'static str {
        if self.first.is_some() {
            "prompt_connect_second"
        } else {
            "prompt_connect_first"
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn settings(&self) -> ToolSettings {
        let mut rows = vec![Field {
            key: TYPE,
            value: FieldValue::Choice {
                options: &TYPES,
                selected: usize::from(self.spline),
            },
        }];
        if !self.spline {
            rows.push(Field {
                key: ARC_ENDS,
                value: FieldValue::Choice {
                    options: &ARC_ENDS_KINDS,
                    selected: usize::from(self.first_only),
                },
            });
        }
        if self.spline {
            rows.push(Field {
                key: CONTINUITY,
                value: FieldValue::Choice {
                    options: &CONTINUITIES,
                    selected: self.continuity,
                },
            });
            if self.continuity > 0 {
                rows.extend((TENSIONS.iter().zip(self.tension)).map(|(key, v)| Field {
                    key,
                    value: FieldValue::Number(v),
                }));
            }
        }
        ToolSettings {
            rows,
            more: Vec::new(),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            (TYPE, FieldValue::Choice { selected, .. }) if selected < TYPES.len() => {
                self.spline = selected == 1;
                true
            }
            (ARC_ENDS, FieldValue::Choice { selected, .. }) => {
                self.first_only = selected == 1;
                true
            }
            (CONTINUITY, FieldValue::Choice { selected, .. }) if selected < CONTINUITIES.len() => {
                self.continuity = selected;
                true
            }
            (key, FieldValue::Number(v)) if (TENSION[0]..=TENSION[1]).contains(&v) => {
                let Some(k) = TENSIONS.iter().position(|t| *t == key) else {
                    return false;
                };
                self.tension[k] = v;
                true
            }
            _ => false,
        }
    }

    fn row_help(&self, key: &str, lang: crate::i18n::Lang) -> String {
        let text = match key {
            ARC_ENDS => "connect_arc_ends_help",
            CONTINUITY => "connect_continuity_help",
            key if TENSIONS.contains(&key) => "connect_tension_help",
            _ => return String::new(),
        };
        crate::i18n::tr(lang, text).to_owned()
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refusal.take()
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        let Some(id) = element_at(cx, p) else {
            return Flow::Continue;
        };
        let Some(sketch) = cx.doc.sketch(sketch_id) else {
            return Flow::Finish;
        };
        let Some(end) = end_near(sketch, id, p) else {
            return Flow::Continue;
        };
        let Some((first, click)) = self.first else {
            self.first = Some((id, p));
            return Flow::Continue;
        };
        let Some(start) = end_near(sketch, first, click) else {
            self.first = None;
            return Flow::Continue;
        };
        if start.0 == end.0 {
            return Flow::Continue;
        }
        let mut trial = sketch.clone();
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        if self
            .join(&mut trial, (first, start), (id, end), role)
            .is_none()
        {
            self.refusal = (!self.spline).then_some("err_connect_arcs");
            return Flow::Continue;
        }
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            *s = trial;
        }
        cx.selection.clear();
        Flow::Finish
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arc_leaves_tangentially_and_reaches_the_second_end() {
        let p1 = DVec2::new(0.0, 0.0);
        let p2 = DVec2::new(10.0, 10.0);
        // Leaving along +x, turning left: centre (0, 10), radius 10.
        let (arc, reversed) = arc_from(p1, DVec2::X, p2).unwrap();
        assert!(!reversed);
        let SketchEntity::Arc { center, .. } = arc else {
            unreachable!()
        };
        assert!(center.distance(DVec2::new(0.0, 10.0)) < 1e-12);
        // Leaving along +y towards (10, 10) turns right: stored the other way.
        let (arc, reversed) = arc_from(p1, DVec2::Y, p2).unwrap();
        assert!(reversed);
        assert!(
            matches!(arc, SketchEntity::Arc { center, .. } if center.distance(DVec2::new(10.0, 0.0)) < 1e-12)
        );
        assert!(arc_from(p1, DVec2::X, DVec2::new(5.0, 0.0)).is_none());
    }
}
