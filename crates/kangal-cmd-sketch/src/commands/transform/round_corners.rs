// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offset with rounded outer corners: everywhere at the distance from the
//! original, as a cutter of that radius runs around it
//! (docs/design/sketch-options.md).

use super::Offset;
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The arcs of an offset: after which copy, the arc, and whether it runs from
/// the next copy to this one (arcs run counter-clockwise).
pub(super) fn arcs(o: &Offset) -> Vec<(usize, SketchEntity, bool)> {
    let n = o.curves.len();
    let end = |k: usize, last: bool| -> Option<DVec2> {
        let (a, b) = geom2::ends(&o.curves[k])?;
        Some(if last != o.reversed[k] { b } else { a })
    };
    let arc = |(k, center): (usize, &Option<DVec2>)| {
        let center = (*center)?;
        let (p, q) = (end(k, true)?, end((k + 1) % n, false)?);
        let from_next = (p - center).perp_dot(q - center) < 0.0;
        let (start, end) = if from_next { (q, p) } else { (p, q) };
        Some((k, SketchEntity::Arc { center, start, end }, from_next))
    };
    o.round.iter().enumerate().filter_map(arc).collect()
}

pub(super) fn curves(o: &Offset) -> Vec<SketchEntity> {
    arcs(o).into_iter().map(|a| a.1).collect()
}

/// Ties the arc to the copies it joins. The copies' ends stand on the normals
/// at the original corner, so one tangency leaves the arc nothing to do.
pub(super) fn join(
    s: &mut Sketch,
    arc: ElementId,
    copy: Ref,
    here: Ref,
    next: Ref,
    from_next: bool,
) {
    let (start, end) = if from_next {
        (next, here)
    } else {
        (here, next)
    };
    for (own, to) in [(Ref::start(arc), start), (Ref::end(arc), end)] {
        s.constrain(ConstraintKind::Coincident { a: own, b: to });
    }
    let kind = ConstraintKind::Tangent {
        a: Ref::curve(arc),
        b: copy,
        side: 1,
    };
    let kind = crate::constrain::on_current_branch(s, kind);
    s.constrain(kind);
}
