// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offset to both sides with its ends closed: the two copies of an open
//! chain become one closed outline, by straight lines or half circles
//! (docs/design/sketch-options.md). A slot, a rib or a sheet along a centre
//! line is one Offset this way.

use super::Offset;
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, OffsetJoint, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The choices of the row Close the ends.
pub(super) const CAPS: [&str; 3] = ["offset_caps_none", "offset_caps_line", "offset_caps_round"];

/// Is it a chain with two free ends?
fn open(o: &Offset) -> bool {
    o.joints.last() == Some(&OffsetJoint::Open)
        && !o.round.last().is_some_and(Option::is_some)
        && !o
            .curves
            .iter()
            .any(|c| c.is_closed_curve() || matches!(c, SketchEntity::Circle { .. }))
}

/// One end of a chain: which of its elements, and the part travelled last
/// (or first).
fn end_of(o: &Offset, last: bool) -> (usize, Part) {
    let k = if last { o.curves.len() - 1 } else { 0 };
    let part = if last != o.reversed[k] {
        Part::End
    } else {
        Part::Start
    };
    (k, part)
}

fn at(curve: &SketchEntity, part: Part) -> Option<DVec2> {
    let (a, b) = geom2::ends(curve)?;
    Some(if part == Part::End { b } else { a })
}

/// The cap at one end, from its place on `a` to that on `b` (an arc runs
/// counter-clockwise, so it may start on `b`), with whether it does.
fn cap(a: &Offset, b: &Offset, last: bool, round: bool) -> Option<(SketchEntity, bool)> {
    let ((i, part), (j, other)) = (end_of(a, last), end_of(b, last));
    let (p, q) = (at(&a.curves[i], part)?, at(&b.curves[j], other)?);
    if !round {
        return Some((SketchEntity::Line { a: p, b: q }, false));
    }
    let center = (p + q) / 2.0;
    let travel = geom2::travel_dir(&a.curves[i], a.reversed[i], last)?;
    let out = if last { travel } else { -travel };
    // Counter-clockwise from `p` the arc bulges to the right of `p` to `q`.
    let from_b = (q - p).perp().dot(out) > 0.0;
    let (start, end) = if from_b { (q, p) } else { (p, q) };
    Some((SketchEntity::Arc { center, start, end }, from_b))
}

/// The pairs of copies on the two sides of one chain.
fn pairs(plan: &[Offset]) -> impl Iterator<Item = (usize, &Offset, &Offset)> {
    plan.windows(2)
        .enumerate()
        .filter(|(_, w)| w[0].ids == w[1].ids && open(&w[0]))
        .map(|(k, w)| (k, &w[0], &w[1]))
}

/// The caps of `plan`, for the preview.
pub(super) fn curves(plan: &[Offset], caps: usize) -> Vec<SketchEntity> {
    if caps == 0 {
        return Vec::new();
    }
    pairs(plan)
        .flat_map(|(_, a, b)| [false, true].map(|last| cap(a, b, last, caps == 2)))
        .flatten()
        .map(|c| c.0)
        .collect()
}

/// Adds the caps to the sketch: `made` holds the copies of each offset of
/// `plan`.
pub(super) fn add(s: &mut Sketch, plan: &[Offset], made: &[Vec<ElementId>], caps: usize) {
    if caps == 0 {
        return;
    }
    for (k, a, b) in pairs(plan) {
        let (Some(on_a), Some(on_b)) = (made.get(k), made.get(k + 1)) else {
            continue;
        };
        if on_a.is_empty() || on_b.is_empty() {
            continue;
        }
        for last in [false, true] {
            let Some((curve, from_b)) = cap(a, b, last, caps == 2) else {
                continue;
            };
            let round = caps == 2;
            let new = s.add(curve);
            let ((i, part), (j, other)) = (end_of(a, last), end_of(b, last));
            let place = |id: ElementId, part: Part| Ref {
                part,
                ..Ref::curve(id)
            };
            let (pa, pb) = (place(on_a[i], part), place(on_b[j], other));
            let (start, end) = if from_b { (pb, pa) } else { (pa, pb) };
            for (own, to) in [(Ref::start(new), start), (Ref::end(new), end)] {
                s.constrain(ConstraintKind::Coincident { a: own, b: to });
            }
            if round {
                // The ends stand opposite each other on the normal: one
                // tangency leaves the half circle nothing to do.
                let kind = ConstraintKind::Tangent {
                    a: Ref::curve(new),
                    b: Ref::curve(on_a[i]),
                    side: 1,
                };
                let kind = crate::constrain::on_current_branch(s, kind);
                s.constrain(kind);
            }
        }
    }
}
