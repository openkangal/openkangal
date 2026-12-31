// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which constraints copied and moved elements keep.

use crate::constrain::{measure, on_current_branch};
use crate::sketch::{ConstraintId, ConstraintKind, ElementId, Geom, Ref, Sketch, SketchEntity};
use std::collections::HashMap;

/// Gives the copies `map` leads to the constraints of the originals `ids`:
/// those that hold among them (`internal`) and those that tie them to what
/// was not copied (`external`).
pub(in crate::commands) fn copy_constraints(
    s: &mut Sketch,
    ids: &[ElementId],
    map: &HashMap<ElementId, ElementId>,
    internal: bool,
    external: bool,
) {
    let originals = |id: ElementId| ids.contains(&id);
    let wanted: Vec<(ConstraintKind, bool)> = s
        .constraints
        .iter()
        .filter_map(|c| {
            let inner = inside(&c.kind, &|id| map.contains_key(&id));
            let touches = c
                .kind
                .refs()
                .iter()
                .any(|r| r.element().is_some_and(originals));
            let take = if inner {
                internal
            } else {
                touches && external && !matches!(c.kind, ConstraintKind::Fix { .. })
            };
            take.then(|| (c.kind.clone(), inner))
        })
        .collect();
    for (kind, inner) in wanted {
        let kind = super::super::modify::map_refs(&kind, |r| match r.geom {
            Geom::Element(id) if map.contains_key(&id) => Ref {
                geom: Geom::Element(map[&id]),
                part: r.part,
            },
            _ => r,
        });
        if inner {
            if holds(s, &kind) {
                let kind = refreshed(s, kind);
                s.constrain(kind);
            }
        } else {
            keep_external(s, kind);
        }
    }
}

/// Is the constraint, on the geometry as it now is, still met by what it
/// says about direction? (A moved or turned line may no longer be level.)
/// Whether constraint `id` is met by the geometry as it stands: a solve
/// of a copy with that constraint alone moves nothing.
pub(super) fn satisfied(sketch: &Sketch, id: ConstraintId) -> bool {
    let mut copy = sketch.clone();
    copy.constraints.retain(|c| c.id == id);
    let solved = crate::constrain::solve(&mut copy, &[]);
    if solved.status == kangal_solve::Status::Inconsistent {
        return false;
    }
    sketch.elements.iter().zip(&copy.elements).all(|(a, b)| {
        a.points()
            .iter()
            .zip(b.points())
            .all(|(p, q)| p.1.distance(q.1) <= 1.0e-7)
    })
}

pub(super) fn holds(sketch: &Sketch, kind: &ConstraintKind) -> bool {
    let dir = |r: &Ref| match r
        .element()
        .and_then(|id| sketch.element(id))
        .map(|e| e.curve.clone())
    {
        Some(SketchEntity::Line { a, b }) => Some(b - a),
        _ => None,
    };
    match kind {
        ConstraintKind::Horizontal { line } => {
            dir(line).is_some_and(|d| d.y.abs() <= 1.0e-9 * d.length().max(1.0))
        }
        ConstraintKind::Vertical { line } => {
            dir(line).is_some_and(|d| d.x.abs() <= 1.0e-9 * d.length().max(1.0))
        }
        ConstraintKind::Fix { .. } => false,
        _ => true,
    }
}

/// Brings a constraint copied or kept onto the geometry as it now is: the
/// branch it records and the value of a dimension.
pub(super) fn refreshed(sketch: &Sketch, kind: ConstraintKind) -> ConstraintKind {
    let mut kind = on_current_branch(sketch, kind);
    if kind.value().is_some() {
        if let Some(v) = measure(sketch, &kind) {
            kind.set_value(v);
        }
    }
    kind
}

/// Adds an external constraint of a copy, or drops it: a dimension is
/// measured on the copy (the tie stays, the value is the copy's); a
/// geometric constraint stays only when the copy already meets it.
pub(super) fn keep_external(s: &mut Sketch, kind: ConstraintKind) {
    if kind.value().is_some() {
        let kind = refreshed(s, kind);
        s.constrain(kind);
        return;
    }
    let id = s.constrain(kind);
    if !satisfied(s, id) {
        s.unconstrain(id);
    }
}

/// Does every reference of the constraint point into `set` (and none at the
/// origin or an axis)?
pub(super) fn inside(kind: &ConstraintKind, set: &dyn Fn(ElementId) -> bool) -> bool {
    kind.refs().iter().all(|r| match r.geom {
        Geom::Element(id) => set(id),
        _ => false,
    })
}
