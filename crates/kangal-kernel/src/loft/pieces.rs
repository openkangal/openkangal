// SPDX-License-Identifier: AGPL-3.0-or-later
//! Section curves cut at their corners. A polyline kept as one curve turns
//! sharply between its ends; a skin over it would have a crease within a face.

use crate::bspline::{BsplineCurve, TANGENT_BREAK};

/// `curve` in pieces that run smoothly, in order: cut at the knots where its
/// tangent turns. A curve without corners stays as it is.
pub fn cut_at_corners(curve: &BsplineCurve) -> Vec<BsplineCurve> {
    let whole = || vec![curve.clone()];
    let [first, last] = curve.domain();
    let knots = curve.knots();
    let breaks = curve.breaks();
    // The tangent can turn only where as many knots meet as the degree.
    let loose: Vec<f64> = (breaks.iter().copied())
        .filter(|&t| t > first && t < last)
        .filter(|t| knots.iter().filter(|k| *k == t).count() >= curve.degree())
        .collect();
    let ends: Vec<f64> = [first].into_iter().chain(loose).chain([last]).collect();
    let runs: Result<Vec<BsplineCurve>, _> = (ends.windows(2))
        .map(|w| curve.segment(w[0], w[1]))
        .collect();
    let Ok(runs) = runs else { return whole() };
    let mut cuts = vec![first];
    for (k, pair) in runs.windows(2).enumerate() {
        let (before, after) = (pair[0].end_tangent(), pair[1].start_tangent());
        if before.angle_between(after) > TANGENT_BREAK {
            cuts.push(ends[k + 1]);
        }
    }
    if cuts.len() == 1 {
        return whole();
    }
    cuts.push(last);
    (cuts.windows(2).map(|w| curve.segment(w[0], w[1])))
        .collect::<Result<_, _>>()
        .unwrap_or_else(|_| whole())
}
