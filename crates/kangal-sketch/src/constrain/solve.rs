// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solving a sketch: with a drag, constraint by constraint when all together
//! fail, and the results back onto the sketch (docs/design/solver.md §8).

use super::diagnosis::DirectionTies;
use super::equations::linear;
use super::system::{curve_at, system_of};
use super::{
    flipped, free_curve, inverted, is_degenerate, measure, Drag, ElementStatus, Solved, OWN,
};
use crate::sketch::{
    ConstraintId, ConstraintKind, ElementId, Geom, Part, Ref, Sketch, SketchEntity,
};
use glam::DVec2;
use kangal_solve::{Equation, Options, Status};

/// Solves the sketch's constraints and writes the new geometry back when they
/// can all be met and no element collapses (see `DEGENERATE_TOL`). Nothing
/// moves otherwise; a collapse is reported as `Inconsistent` on the collapsed
/// elements and the constraints that refer to them.
///
/// A distance between two lines holds them parallel but counts as one equation:
/// when the parallelism it brings is all that repeats other
/// constraints (both lines held horizontal, by constraints or by their points),
/// the sketch is solved with only the second line's start held for those
/// distances, and the result stands when it is no longer over-constrained and
/// the lines are still parallel.
///
/// Only active, driving constraints are solved: a deactivated constraint is
/// left out, and a reference dimension is measured on the solved geometry
/// afterwards ([`measure_references`]).
pub fn solve(sketch: &mut Sketch, drag: &[Drag]) -> Solved {
    let tangents = free_curve::offset_source_tangents(sketch);
    let mut solved = solve_driving(sketch, drag);
    // The end tangents of a spline are set after its points are placed; an
    // offset of that spline follows them in a second pass.
    if free_curve::offset_source_tangents(sketch) != tangents {
        solved = solve_driving(sketch, drag);
    }
    measure_references(sketch);
    solved
}

/// Writes into every reference (driven) dimension the value the geometry has
/// now (shown in brackets).
pub fn measure_references(sketch: &mut Sketch) {
    let values: Vec<(usize, f64)> = sketch
        .constraints
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_reference() && c.kind.value().is_some())
        .filter_map(|(i, c)| Some((i, measure(sketch, &c.kind)?)))
        .collect();
    for (i, v) in values {
        let kind = &mut sketch.constraints[i].kind;
        let v = match kind {
            ConstraintKind::Angle { .. } => v,
            _ => v.abs(),
        };
        if kind.value() != Some(v) {
            kind.set_value(v);
        }
    }
}

fn solve_driving(sketch: &mut Sketch, drag: &[Drag]) -> Solved {
    let line_distances: Vec<ConstraintId> = sketch
        .constraints
        .iter()
        .filter(|c| c.drives())
        .filter(|c| match &c.kind {
            ConstraintKind::Distance { a, b, .. } => {
                matches!(b.geom, Geom::Element(_))
                    && DirectionTies::key_of(sketch, a).is_some()
                    && DirectionTies::key_of(sketch, b).is_some()
            }
            _ => false,
        })
        .map(|c| c.id)
        .collect();
    if line_distances.is_empty() {
        return solve_once(sketch, drag, &[]);
    }
    let mut first = sketch.clone();
    let solved = solve_once(&mut first, drag, &[]);
    // Whichever constraint the solve flags (the one made last), the
    // parallelism of a line distance may be what repeats it.
    let suspects = line_distances;
    if solved.status == Status::Over {
        let mut second = sketch.clone();
        let again = solve_once(&mut second, drag, &suspects);
        let parallel = suspects.iter().all(|c| {
            let Some(ConstraintKind::Distance { a, b, .. }) =
                second.constraint(*c).map(|k| k.kind.clone())
            else {
                return false;
            };
            let dir = |r: &Ref| match r.geom {
                Geom::HAxis => Some(DVec2::X),
                Geom::VAxis => Some(DVec2::Y),
                Geom::Element(id) => match second.element(id).map(|e| &e.curve) {
                    Some(SketchEntity::Line { a, b }) => (*b - *a).try_normalize(),
                    _ => None,
                },
                _ => None,
            };
            dir(&a)
                .zip(dir(&b))
                .is_some_and(|(u, v)| u.perp_dot(v).abs() < 1e-7)
        });
        if parallel && again.status != Status::Over && again.status != Status::Inconsistent {
            *sketch = second;
            return again;
        }
    }
    *sketch = first;
    solved
}

/// [`solve`] once; the line distances `single` hold only the second line's
/// start.
fn solve_once(sketch: &mut Sketch, drag: &[Drag], single: &[ConstraintId]) -> Solved {
    // One convention for angles, whatever wrote them.
    for c in &mut sketch.constraints {
        c.kind.normalize();
    }
    let (mut m, unusable) = system_of(sketch, single);
    let dragging = !drag.is_empty();
    for d in drag {
        if let Some(p) = m.point(&d.point) {
            for (u, v) in [(p.0, d.to.x), (p.1, d.to.y)] {
                m.sys
                    .add(Equation::soft(linear(vec![(u, 1.0)], -v), u32::MAX, 1e-3));
            }
        }
    }
    let report = m.sys.solve(&Options {
        diagnose: !dragging,
        ..Options::default()
    });

    // A solution that collapses an element (a line to a point, a circle to
    // nothing) is valid to the solver but not to a sketch: it is not written
    // back. Elements that were already degenerate before the solve are exempt,
    // so old degenerate geometry cannot make every later solve fail.
    let mut degenerate: Vec<ElementId> = Vec::new();
    let mut solution: Vec<(usize, SketchEntity)> = Vec::new();
    let offset_pairs: Vec<(ElementId, ElementId)> = sketch
        .constraints
        .iter()
        .filter(|c| c.drives())
        .filter_map(|c| match &c.kind {
            ConstraintKind::Offset { links, .. } => Some(links),
            _ => None,
        })
        .flatten()
        .filter_map(|l| Some((l.copy.element()?, l.source.element()?)))
        .collect();
    if report.converged() {
        for (index, e) in sketch.elements.iter().enumerate() {
            let Some(u) = m.unknowns(e.id) else { continue };
            let v = |i: usize| m.sys.value(u[i]);
            let new = curve_at(&e.curve, u.len(), v);
            if (is_degenerate(&new) && !is_degenerate(&e.curve)) || flipped(&e.curve, &new) {
                degenerate.push(e.id);
            }
            solution.push((index, new));
        }
        // An offset copy turned inside out meets every equation and looks like
        // a valid element, so it is checked against its source.
        let new_curve = |id: ElementId| {
            let index = sketch.elements.iter().position(|e| e.id == id)?;
            solution.iter().find(|s| s.0 == index).map(|s| &s.1)
        };
        for (copy, source) in &offset_pairs {
            if let (Some(c), Some(s)) = (new_curve(*copy), new_curve(*source)) {
                if inverted(s, c) && !degenerate.contains(copy) {
                    degenerate.push(*copy);
                }
            }
        }
        if degenerate.is_empty() {
            for (index, new) in solution {
                if new != sketch.elements[index].curve {
                    sketch.elements[index].curve = new;
                }
            }
        }
    }
    crate::spline::apply_tangents(sketch);

    // An element's own equations are not constraints the user could remove.
    let tags = |t: Vec<u32>| -> Vec<ConstraintId> {
        t.into_iter()
            .filter(|&t| t != OWN)
            .map(ConstraintId)
            .collect()
    };
    let redundant = tags(report.redundant());
    let mut conflicting = tags(report.conflicting());
    conflicting.extend(unusable.iter().copied());
    // Elements and constraints blamed by the solver, before degeneracy is added.
    let blamed = conflicting.clone();
    // Constraints that refer to a collapsed element are the conflicting ones.
    conflicting.extend(
        sketch
            .constraints
            .iter()
            .filter(|c| {
                c.kind
                    .refs()
                    .iter()
                    .any(|r| r.element().is_some_and(|id| degenerate.contains(&id)))
            })
            .map(|c| c.id),
    );
    conflicting.sort();
    conflicting.dedup();
    let touched = |list: &[ConstraintId], id: ElementId| {
        list.iter().any(|c| {
            sketch
                .constraint(*c)
                .is_some_and(|c| c.kind.refs().iter().any(|r| r.element() == Some(id)))
        })
    };
    // When the solve finds no solution at all, the elements tied by a
    // constraint to a conflicting one could not move with it: the brown
    // "not changed". (A solution that only collapses an element leaves its
    // neighbours their status.)
    let failed = !report.converged() && !blamed.is_empty();
    let red: Vec<ElementId> = m
        .params
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| touched(&blamed, *id))
        .collect();
    let tied_to_red = |id: ElementId| {
        sketch.constraints.iter().filter(|c| c.drives()).any(|c| {
            let refs = c.kind.refs();
            refs.iter().any(|r| r.element() == Some(id))
                && refs
                    .iter()
                    .any(|r| r.element().is_some_and(|e| red.contains(&e)))
        })
    };
    let elements = m
        .params
        .iter()
        .map(|(id, u)| {
            // Neighbours of a collapsed element keep the status they had.
            let status = if degenerate.contains(id) || touched(&blamed, *id) {
                ElementStatus::Inconsistent
            } else if failed && !sketch.is_linked(*id) && tied_to_red(*id) {
                ElementStatus::NotChanged
            } else if touched(&redundant, *id) {
                ElementStatus::Over
            } else if sketch.is_linked(*id) || u.iter().all(|p| report.determined(*p)) {
                // A linked element is fixed: defined by its 3D source.
                ElementStatus::Iso
            } else {
                ElementStatus::Under
            };
            (*id, status)
        })
        .collect();
    let mut status = report.status();
    if !unusable.is_empty() || !degenerate.is_empty() {
        status = Status::Inconsistent;
    }
    Solved {
        status,
        dof: report.dof(),
        elements,
        redundant,
        conflicting,
    }
}

/// Before the solve that follows the new constraint `id`: when it is a
/// tangency or a coincidence on a circle or an arc, solves a copy of the
/// sketch with those radii held at their values and keeps that solution if
/// it meets every constraint. The circle then moves to the contact instead
/// of growing to it (the radius is kept); where only a new radius can
/// meet the constraint, the ordinary solve that follows changes it.
pub fn settle_keeping_radii(sketch: &mut Sketch, id: ConstraintId) {
    let Some(c) = sketch.constraint(id) else {
        return;
    };
    if !matches!(
        c.kind,
        ConstraintKind::Tangent { .. } | ConstraintKind::Coincident { .. }
    ) {
        return;
    }
    let held: Vec<(Ref, f64)> = c
        .kind
        .refs()
        .into_iter()
        .filter(|r| r.part == Part::Curve)
        .filter_map(|r| {
            let id = r.element()?;
            if sketch.is_linked(id) {
                return None;
            }
            match sketch.element(id)?.curve {
                SketchEntity::Circle { radius, .. } => Some((r, radius)),
                SketchEntity::Arc { center, start, .. } => Some((r, start.distance(center))),
                _ => None,
            }
        })
        .collect();
    if held.is_empty() {
        return;
    }
    let mut trial = sketch.clone();
    for (circle, value) in held {
        trial.constrain(ConstraintKind::Radius { circle, value });
    }
    if solve(&mut trial, &[]).status != Status::Inconsistent {
        sketch.elements = trial.elements;
    }
}

/// Before the solve that follows new values typed for element `id`: solves a
/// copy of the sketch with the element held as it is now and keeps that
/// solution if it meets every constraint. What is related to it (the copies
/// of its pattern, its mirror image, its offset) then follows, instead of
/// pulling it back halfway; where the constraints do not let it stay, the
/// ordinary solve that follows moves it.
pub fn settle_holding(sketch: &mut Sketch, id: ElementId) {
    let mut trial = sketch.clone();
    let held = super::on_current_branch(
        &trial,
        ConstraintKind::Fix {
            geom: Ref::curve(id),
            values: Vec::new(),
        },
    );
    trial.constrain(held);
    if solve(&mut trial, &[]).status != Status::Inconsistent {
        sketch.elements = trial.elements;
    }
}
