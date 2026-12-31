// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two staggered rows: no copy stands along the second direction alone, so
//! the distance of the rows is measured to the copy half a spacing further.

use super::{anchor_of, neighbour, Along};
use crate::constrain::{measure, on_current_branch};
use crate::sketch::{ConstraintKind, Geom, Measure, PatternCopy, Ref, Sketch};
use glam::DVec2;

/// The copy the distance of the rows is measured to, where no neighbour has
/// it.
fn beside(copies: &[PatternCopy]) -> Option<&PatternCopy> {
    if neighbour(copies, 1).is_some() {
        return None;
    }
    neighbour(copies, 0)?;
    copies.iter().find(|c| c.step[0] != 0 && c.step[1] != 0)
}

/// One step along direction `d`, from the copies as they stand (`at` is the
/// original's first point).
pub(super) fn second_step(
    s: &Sketch,
    at: DVec2,
    copies: &[PatternCopy],
    d: usize,
) -> Option<DVec2> {
    if d != 1 {
        return None;
    }
    let from = |c: &PatternCopy| {
        let p = anchor_of(s, c.elements.first()?.element()?)?.1;
        Some(p - at)
    };
    let (copy, along) = (beside(copies)?, neighbour(copies, 0)?);
    let one = from(along)? / f64::from(along.step[0]);
    Some((from(copy)? - one * f64::from(copy.step[0])) / f64::from(copy.step[1]))
}

fn between(k: &ConstraintKind, p: Ref, q: Ref) -> bool {
    match k {
        ConstraintKind::Distance { a, b, .. } | ConstraintKind::DirectedDistance { a, b, .. } => {
            (*a, *b) == (p, q) || (*a, *b) == (q, p)
        }
        _ => false,
    }
}

fn first_of(s: &Sketch, elements: &[Ref]) -> Option<Ref> {
    Some(anchor_of(s, elements.first()?.element()?)?.0)
}

/// Takes the dimension away again before the pattern changes.
pub(super) fn drop_spacing(s: &mut Sketch, source: &[Ref], copies: &[PatternCopy]) {
    let ends = beside(copies).and_then(|c| Some((first_of(s, source)?, first_of(s, &c.elements)?)));
    if let Some((a, b)) = ends {
        s.constraints.retain(|c| !between(&c.kind, a, b));
    }
}

/// The dimension that holds the rows apart: level or upright where the
/// directions are those of the sketch axes, so that it shows the spacing;
/// straight to the copy otherwise.
pub(super) fn add_spacing(s: &mut Sketch, a: Ref, along: &[Along; 2], copies: &[PatternCopy]) {
    let Some(b) = beside(copies).and_then(|c| first_of(s, &c.elements)) else {
        return;
    };
    let axis = |d: usize| along[d].line.map(|l| l.geom);
    let dir = match (axis(0), axis(1)) {
        (Some(Geom::HAxis), Some(Geom::VAxis)) => Some(Measure::Vertical),
        (Some(Geom::VAxis), Some(Geom::HAxis)) => Some(Measure::Horizontal),
        _ => None,
    };
    let kind = match dir {
        Some(dir) => ConstraintKind::DirectedDistance {
            a,
            b,
            value: 0.0,
            side: 1,
            dir,
        },
        None => ConstraintKind::Distance {
            a,
            b,
            value: 0.0,
            side: 0,
        },
    };
    let mut kind = on_current_branch(s, kind);
    if let Some(v) = measure(s, &kind) {
        kind.set_value(v.abs());
        kind.normalize();
        s.constrain(kind);
    }
}
