// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tri-Tangent Circle (the Circle family): a circle tangent to three
//! clicked elements (lines, circles, arcs, ellipses), with the three
//! tangencies as constraints.
//!
//! The clicks choose the solution, so that the circle touches each
//! element near the place it was clicked. The circle is found by the
//! sketch solver on a scratch sketch that holds only the three elements,
//! fixed, so nothing already drawn moves; the start guess is the circle
//! through the points of the elements nearest the clicks, the tangency
//! branches (which side of a line, inside or outside a circle) are read
//! from it. Three elements with no such circle leave the tool waiting for a
//! new first element, its prompt saying so; a click on empty space does
//! nothing.
use super::modify::element_at;
use super::sketch_shapes::circumcenter;
use crate::command::{Command, Cx, Flow, Request};
use crate::constrain::{on_current_branch, solve};
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;

#[derive(Default)]
pub struct TriTangent {
    /// The elements clicked so far and where.
    picks: Vec<(ElementId, DVec2)>,
    /// The last three elements had no tangent circle.
    failed: bool,
}

/// The circle tangent to the three elements of `picks` near the clicks;
/// `None` when the solver finds none.
pub fn tri_tangent(sketch: &Sketch, picks: &[(ElementId, DVec2)]) -> Option<(DVec2, f64)> {
    let touch: Vec<DVec2> = picks
        .iter()
        .map(|(id, p)| Some(geom2::nearest_point(&sketch.element(*id)?.curve, *p)))
        .collect::<Option<_>>()?;
    let (center, radius) = match circumcenter(touch[0], touch[1], touch[2]) {
        Some(c) => (c, c.distance(touch[0])),
        None => {
            let c = (touch[0] + touch[1] + touch[2]) / 3.0;
            (c, touch.iter().map(|t| t.distance(c)).sum::<f64>() / 3.0)
        }
    };
    if !(radius.is_finite() && radius > 1.0e-9) {
        return None;
    }
    // The scratch sketch: the three elements, fixed, and the guess.
    let mut scratch = sketch.clone();
    scratch.constraints.clear();
    scratch
        .elements
        .retain(|e| picks.iter().any(|(id, _)| *id == e.id));
    for (id, _) in picks {
        let kind = on_current_branch(
            &scratch,
            ConstraintKind::Fix {
                geom: Ref::curve(*id),
                values: Vec::new(),
            },
        );
        scratch.constrain(kind);
    }
    let circle = scratch.add(SketchEntity::Circle { center, radius });
    for (id, _) in picks {
        let kind = on_current_branch(
            &scratch,
            ConstraintKind::Tangent {
                a: Ref::curve(*id),
                b: Ref::curve(circle),
                side: 1,
            },
        );
        scratch.constrain(kind);
    }
    let solved = solve(&mut scratch, &[]);
    if solved.status == Status::Inconsistent {
        return None;
    }
    match scratch.element(circle)?.curve {
        SketchEntity::Circle { center, radius } if radius > 1.0e-9 => Some((center, radius)),
        _ => None,
    }
}

impl Command for TriTangent {
    fn id(&self) -> &'static str {
        "circle_tritangent"
    }

    fn prompt(&self) -> &'static str {
        match self.picks.len() {
            0 if self.failed => "prompt_tritangent_none",
            0 => "prompt_tritangent_first",
            1 => "prompt_tritangent_second",
            _ => "prompt_tritangent_third",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some(id) = element_at(cx, p) else {
            return Flow::Continue;
        };
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        // An element clicked twice counts once.
        if self.picks.iter().any(|(e, _)| *e == id) {
            return Flow::Continue;
        }
        let tangent = cx.doc.sketch(sketch_id).is_some_and(|s| {
            s.element(id).is_some_and(|e| {
                matches!(
                    e.curve,
                    SketchEntity::Line { .. }
                        | SketchEntity::Circle { .. }
                        | SketchEntity::Arc { .. }
                        | SketchEntity::Ellipse { .. }
                )
            })
        });
        if !tangent {
            return Flow::Continue;
        }
        self.failed = false;
        self.picks.push((id, p));
        if self.picks.len() < 3 {
            return Flow::Continue;
        }
        let picks = std::mem::take(&mut self.picks);
        let Some((center, radius)) = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| tri_tangent(s, &picks))
        else {
            self.failed = true;
            return Flow::Continue;
        };
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let circle = s.add(SketchEntity::Circle { center, radius });
            let role = match cx.element_mode {
                ElementRole::Axis => ElementRole::Standard,
                role => role,
            };
            s.set_role(circle, role);
            for (id, _) in &picks {
                let kind = on_current_branch(
                    s,
                    ConstraintKind::Tangent {
                        a: Ref::curve(*id),
                        b: Ref::curve(circle),
                        side: 1,
                    },
                );
                s.constrain(kind);
            }
        }
        cx.selection.clear();
        Flow::Finish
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

    /// The incircle of a triangle, and the circle in the corner of two
    /// lines touching a circle from outside: the clicks pick the solution.
    #[test]
    fn the_clicks_choose_the_tangent_circle() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let a = s.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(40.0, 0.0),
        });
        let b = s.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(0.0, 30.0),
        });
        let c = s.add(SketchEntity::Line {
            a: v(40.0, 0.0),
            b: v(0.0, 30.0),
        });
        // Right triangle 30-40-50: inradius (30 + 40 - 50) / 2 = 10.
        let picks = [(a, v(10.0, 0.0)), (b, v(0.0, 10.0)), (c, v(16.0, 18.0))];
        let (center, radius) = tri_tangent(&s, &picks).unwrap();
        assert!(center.distance(v(10.0, 10.0)) < 1e-7, "{center}");
        assert!((radius - 10.0).abs() < 1e-7);
        // Nothing of the sketch moved.
        assert!(matches!(s.element(c).unwrap().curve,
            SketchEntity::Line { b, .. } if b == v(0.0, 30.0)));
        // Two axes-like lines and a circle away from the corner.
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let h = s.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(100.0, 0.0),
        });
        let w = s.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(0.0, 100.0),
        });
        let o = s.add(SketchEntity::Circle {
            center: v(50.0, 50.0),
            radius: 20.0,
        });
        let picks = [(h, v(20.0, 0.0)), (w, v(0.0, 20.0)), (o, v(36.0, 36.0))];
        let (center, radius) = tri_tangent(&s, &picks).unwrap();
        assert!((center.x - radius).abs() < 1e-7 && (center.y - radius).abs() < 1e-7);
        assert!((center.distance(v(50.0, 50.0)) - (radius + 20.0)).abs() < 1e-7);
        assert!(
            radius < 30.0,
            "the small circle in the corner, not one around: {radius}"
        );
    }
}
