// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints on the points of a spline that is cut into pieces
//! (docs/design/spline.md, "Trim").

use super::{map_refs, Piece};
use crate::sketch::{Constraint, ElementId, Geom, Part, Ref, SketchEntity};

/// Does a constraint name points of `old` as a spline (`refs`: its
/// references to that element)?
pub(super) fn names_points(old: &SketchEntity, refs: &[Ref]) -> bool {
    matches!(old, SketchEntity::Spline { .. }) && refs.iter().any(|r| r.part != Part::Curve)
}

/// `c` with every point of the old spline `id` renamed to the point of a
/// piece at the same place; `None` when the point is cut away.
pub(super) fn moved(
    c: Constraint,
    old: &SketchEntity,
    id: ElementId,
    ids: &[ElementId],
    pieces: &[Piece],
) -> Option<Constraint> {
    let points = |curve: &SketchEntity, id| match curve {
        SketchEntity::Spline { points, closed, .. } => {
            crate::spline::point_refs(id, points, *closed)
        }
        _ => Vec::new(),
    };
    let before = points(old, id);
    let after: Vec<_> = ids
        .iter()
        .zip(pieces)
        .flat_map(|(&i, p)| points(&p.curve, i))
        .collect();
    let target = |r: Ref| -> Option<Ref> {
        if r.geom != Geom::Element(id) || r.part == Part::Curve {
            return Some(r);
        }
        let at = before.iter().find(|b| b.0 == r)?.1;
        after
            .iter()
            .find(|a| a.1.distance(at) < 1.0e-6)
            .map(|a| a.0)
    };
    if c.kind.refs().into_iter().any(|r| target(r).is_none()) {
        return None;
    }
    let kind = map_refs(&c.kind, |r| target(r).unwrap_or(r));
    Some(Constraint { kind, ..c })
}
