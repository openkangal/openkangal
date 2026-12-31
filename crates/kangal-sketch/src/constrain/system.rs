// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sketch as a system of equations, and the values of its unknowns back as
//! curves: what a solve, the search for clashes and the free motions share.

use super::diagnosis::DirectionTies;
use super::equations::equations;
use super::joints::joint;
use super::measure;
use super::model::Model;
use super::rigid::held_by_set;
use super::spline_end::spline_end;
use crate::sketch::{ConstraintId, ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Equation;

/// The equations of the constraints that drive `sketch`, and those that give
/// none. The line distances `single` hold only the second line's start.
pub(super) fn system_of(sketch: &Sketch, single: &[ConstraintId]) -> (Model, Vec<ConstraintId>) {
    let mut m = Model::new(sketch);
    let mut unusable = Vec::new();
    let mut ties = DirectionTies::of(sketch);
    // The rigid sets (Fix Together): constraints within one are held by it.
    let sets: Vec<Vec<ElementId>> = sketch
        .constraints
        .iter()
        .filter(|c| c.drives())
        .filter_map(|c| match &c.kind {
            ConstraintKind::FixTogether { elements, .. } => {
                Some(elements.iter().filter_map(Ref::element).collect())
            }
            _ => None,
        })
        .collect();
    for c in sketch.constraints.iter().filter(|c| c.drives()) {
        if sets.iter().any(|set| held_by_set(&c.kind, set)) {
            // A dimension changed since the set was made cannot be met.
            let off = match (c.kind.value(), measure(sketch, &c.kind)) {
                (Some(v), Some(now)) => (now.abs() - v.abs()).abs() > 1.0e-6 * v.abs().max(1.0),
                _ => false,
            };
            if off {
                unusable.push(c.id);
            }
            continue;
        }
        let at = match &c.kind {
            ConstraintKind::Tangent { a, b, .. } => joint(sketch, a, b),
            ConstraintKind::SameCurvature { end, other } => joint(sketch, end, other),
            _ => None,
        };
        // A spline end tangent to what it meets turns its leg (a handle or
        // the end of its control polygon); without one it sets the spline's
        // end tangent after the solve (crate::spline). It needs the joint.
        if crate::spline::is_spline_tangency(sketch, &c.kind) {
            let legs = at.is_some().then(|| spline_end(&mut m, sketch, &c.kind));
            match legs {
                None => unusable.push(c.id),
                Some(kind) => {
                    if let Some(k) = kind {
                        m.sys.add(Equation::new(k, c.id.0));
                    }
                }
            }
            continue;
        }
        match equations(&mut m, &c.kind, at) {
            Some(mut kinds) => {
                // A distance between two lines holds them parallel; when explicit
                // constraints already tie their directions (both horizontal, a
                // parallelism) it adds only the distance: no purple
                // for a rectangle's width.
                if let ConstraintKind::Distance { a, b, .. } = &c.kind {
                    if kinds.len() == 2 && (single.contains(&c.id) || ties.tied(sketch, a, b)) {
                        kinds.truncate(1);
                    }
                }
                for k in kinds {
                    m.sys.add(Equation::new(k, c.id.0));
                }
            }
            None => unusable.push(c.id),
        }
    }
    (m, unusable)
}

/// The curve `old` with its `count` unknowns at the values `v`, in the order
/// `Model` gives them.
pub(super) fn curve_at(old: &SketchEntity, count: usize, v: impl Fn(usize) -> f64) -> SketchEntity {
    match *old {
        SketchEntity::Spline {
            closed,
            start_tangent,
            end_tangent,
            ref shape,
            ..
        } => {
            let at = |k: usize| DVec2::new(v(2 * k), v(2 * k + 1));
            let mut shape = shape.clone();
            let points = count / 2 - shape.handles.len();
            for (k, h) in shape.handles.iter_mut().enumerate() {
                h.tip = at(points + k);
            }
            SketchEntity::Spline {
                points: (0..points).map(at).collect(),
                closed,
                start_tangent,
                end_tangent,
                shape,
            }
        }
        SketchEntity::Line { .. } => SketchEntity::Line {
            a: DVec2::new(v(0), v(1)),
            b: DVec2::new(v(2), v(3)),
        },
        SketchEntity::Circle { .. } => SketchEntity::Circle {
            center: DVec2::new(v(0), v(1)),
            radius: v(2),
        },
        SketchEntity::Arc { .. } => SketchEntity::Arc {
            center: DVec2::new(v(0), v(1)),
            start: DVec2::new(v(3), v(4)),
            end: DVec2::new(v(5), v(6)),
        },
        SketchEntity::Point { .. } => SketchEntity::Point {
            p: DVec2::new(v(0), v(1)),
        },
        SketchEntity::Ellipse { arc, .. } => {
            let center = DVec2::new(v(0), v(1));
            SketchEntity::Ellipse {
                center,
                major: DVec2::new(v(2), v(3)) - center,
                minor: v(4),
                arc: arc.map(|_| [DVec2::new(v(5), v(6)), DVec2::new(v(7), v(8))]),
            }
        }
    }
}
