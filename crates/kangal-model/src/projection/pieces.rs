// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which of the curves a source gives is which element of the sketch
//! (docs/design/sketch-projection.md, "Several elements of one source"). A
//! face cut twice gives two elements with one source; after a change each
//! takes the curve nearest to where it was, and no two take the same one.

use crate::geom2;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// Points along a curve that say where it lies.
fn samples(curve: &SketchEntity) -> Vec<DVec2> {
    let span = geom2::param_span(curve);
    match curve {
        SketchEntity::Point { p } => vec![*p],
        _ => (0..=8)
            .map(|k| geom2::point_at(curve, span * f64::from(k) / 8.0))
            .collect(),
    }
}

/// How far apart two curves lie at most, whichever way they run.
fn apart(a: &SketchEntity, b: &SketchEntity) -> f64 {
    let one = |a: &SketchEntity, b: &SketchEntity| {
        samples(a)
            .into_iter()
            .map(|p| match b {
                SketchEntity::Point { p: q } => p.distance(*q),
                _ => geom2::distance(b, p),
            })
            .fold(0.0, f64::max)
    };
    one(a, b).max(one(b, a))
}

/// The curve of `found` each of the elements `old` goes on with (`None`: the
/// source does not give so many any more). `suits` tells whether an element
/// may become the curve; one it may not become is taken last.
pub(super) fn assign(
    old: &[&SketchEntity],
    found: &[SketchEntity],
    suits: &dyn Fn(usize, &SketchEntity) -> bool,
) -> Vec<Option<usize>> {
    let mut out = vec![None; old.len()];
    if let ([_], [_]) = (old, found) {
        return vec![Some(0)];
    }
    let mut pairs: Vec<(bool, f64, usize, usize)> = Vec::new();
    for (i, o) in old.iter().enumerate() {
        for (k, f) in found.iter().enumerate() {
            pairs.push((!suits(i, f), apart(o, f), i, k));
        }
    }
    pairs.sort_by(|a, b| {
        (a.0.cmp(&b.0))
            .then(a.1.total_cmp(&b.1))
            .then((a.2, a.3).cmp(&(b.2, b.3)))
    });
    let mut taken = vec![false; found.len()];
    for (_, _, i, k) in pairs {
        if out[i].is_none() && !taken[k] {
            out[i] = Some(k);
            taken[k] = true;
        }
    }
    out
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
mod tests;
