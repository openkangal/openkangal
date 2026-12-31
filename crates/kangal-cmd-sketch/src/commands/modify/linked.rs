// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutting an element that follows the 3D geometry
//! (docs/design/sketch-projection.md, "Modify tools"). The update would put
//! a trimmed projection back to its whole length, so the projection stays
//! whole beside it, as a construction element, and the pieces are ordinary
//! elements held on it: they follow the part as the projection does.

use super::Piece;
use crate::auto_constraint::prune;
use crate::constrain::on_current_branch;
use crate::kernel::spline_shape::SplineForm;
use crate::sketch::{
    ConstraintId, ConstraintKind, ElementId, ElementRole, Part, Ref, Sketch, SketchEntity,
};

/// Makes the linked element `id` an ordinary one; its link goes to a new
/// construction element in the same place, which is returned. `None` when
/// `id` has no link.
pub(in crate::commands) fn release(sketch: &mut Sketch, id: ElementId) -> Option<ElementId> {
    let old = sketch.element(id).cloned()?;
    if !sketch.is_linked(id) {
        return None;
    }
    let whole = sketch.add(old.curve);
    for e in &mut sketch.elements {
        if e.id == whole {
            e.role = ElementRole::Construction;
            e.infinite = old.infinite;
        } else if e.id == id {
            e.infinite = false;
        }
    }
    for link in &mut sketch.links {
        if link.element == id {
            link.element = whole;
        }
    }
    Some(whole)
}

/// Holds the pieces `ids` of a released element on its projection `whole`.
/// A piece of an ellipse is held on the same ellipse, one of a spline by each
/// of its points.
pub(super) fn follow(sketch: &mut Sketch, whole: ElementId, ids: &[ElementId], pieces: &[Piece]) {
    for (id, piece) in ids.iter().zip(pieces) {
        let ends = [
            (Ref::start(*id), Ref::start(whole), piece.start_original),
            (Ref::end(*id), Ref::end(whole), piece.end_original),
        ];
        tie(sketch, whole, *id, ends);
    }
}

/// Holds `id`, which has the curve of `whole` or a part of it, on `whole`;
/// `ends`: its two ends, the end of `whole` each has, and whether it does.
pub(in crate::commands) fn tie(
    sketch: &mut Sketch,
    whole: ElementId,
    id: ElementId,
    ends: [(Ref, Ref, bool); 2],
) {
    let curve = Ref::curve(whole);
    let mut ties = Vec::new();
    match sketch.element(id).map(|e| &e.curve) {
        Some(SketchEntity::Line { .. }) => {}
        Some(SketchEntity::Arc { .. }) => ties.push(ConstraintKind::Concentric {
            a: Ref::curve(id),
            b: curve,
        }),
        Some(SketchEntity::Circle { .. }) => {
            for kind in [
                ConstraintKind::Concentric {
                    a: Ref::curve(id),
                    b: curve,
                },
                ConstraintKind::Equal {
                    a: Ref::curve(id),
                    b: curve,
                },
            ] {
                let kind = on_current_branch(sketch, kind);
                sketch.constrain(kind);
            }
            return;
        }
        Some(SketchEntity::Ellipse { arc, .. }) => {
            let (a, b) = (Ref::curve(id), curve);
            ties.push(ConstraintKind::Concentric { a, b });
            let reversed = false;
            ties.push(ConstraintKind::Parallel { a, b, reversed });
            // An end shared with the whole one says something of its size
            // too, and the other end the rest; without one the sizes do.
            if arc.is_none() || !ends.iter().any(|e| e.2) {
                ties.push(ConstraintKind::Equal { a, b });
                for kind in ties {
                    let kind = on_current_branch(sketch, kind);
                    sketch.constrain(kind);
                }
                return;
            }
        }
        Some(SketchEntity::Spline {
            points,
            closed,
            shape,
            ..
        }) => {
            // Points the curve runs through slide along the whole one;
            // control points do not lie on it.
            if matches!(shape.form, SplineForm::Through) {
                let inner = crate::spline::point_refs(id, points, *closed);
                let inner = inner.into_iter().map(|(r, _)| r);
                let inner = inner.filter(|r| matches!(r.part, Part::Through(_)));
                ties.extend(inner.map(|a| ConstraintKind::Coincident { a, b: curve }));
            }
            if *closed {
                ties.push(ConstraintKind::Coincident {
                    a: Ref::start(id),
                    b: curve,
                });
            }
        }
        _ => return,
    }
    let closed = (sketch.element(id)).is_some_and(|e| e.curve.is_closed_curve());
    let ends = if closed { &[][..] } else { &ends[..] };
    // The ends it shares first: of what says a thing twice the last goes.
    let shared = ends.iter().filter(|e| e.2).map(|e| (e.0, e.1));
    let moved = ends.iter().filter(|e| !e.2).map(|e| (e.0, curve));
    ties.extend(
        shared
            .chain(moved)
            .map(|(a, b)| ConstraintKind::Coincident { a, b }),
    );
    for kind in ties {
        let kind = on_current_branch(sketch, kind);
        sketch.constrain(kind);
    }
}

/// Takes out of the ties made since constraint `from` those that say what
/// the constraints of the tool already say. Call when the tool is done.
pub(in crate::commands) fn settle(sketch: &mut Sketch, from: u32) {
    let ties: Vec<ConstraintId> = sketch
        .constraints
        .iter()
        .filter(|c| c.id.0 >= from)
        .filter(|c| {
            c.kind.refs().iter().any(|r| {
                r.element().is_some_and(|e| {
                    let role = sketch.element(e).map(|e| e.role);
                    sketch.is_linked(e) && role == Some(ElementRole::Construction)
                })
            })
        })
        .map(|c| c.id)
        .collect();
    if !ties.is_empty() {
        prune(sketch, &ties);
    }
}
