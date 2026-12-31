// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compatible curves (docs/design/surface-fitting.md §3): several B-spline
//! curves brought to one degree, one parameter domain and one knot vector
//! without changing their shape, and chains of curves joined into one
//! curve. Skinning needs both: the control points of compatible sections
//! correspond one to one.
//!
//! Everything here is exact (up to rounding): reparametrisation is a linear
//! map of the knots, degree elevation and knot insertion keep the curve,
//! and scaling every weight of a rational curve by one factor does not
//! change it.

use super::{Bspline, BsplineCurve, BsplineError};
use glam::DVec3;

/// Two knots closer than this (relative to the domain) are one knot.
const KNOT_SNAP: f64 = 1e-12;

/// The curve over `[a, b]`, clamped, with the given degree (elevated) and
/// rational when asked (weights 1 added).
fn normalised(
    c: &BsplineCurve,
    a: f64,
    b: f64,
    degree: usize,
    rational: bool,
) -> Result<BsplineCurve, BsplineError> {
    let c = c.to_clamped().reparametrized(a, b)?;
    let c = c.elevate(degree - c.degree())?;
    if rational && !c.is_rational() {
        let n = c.points().len();
        return Bspline::new(
            c.degree(),
            c.knots().to_vec(),
            c.points().to_vec(),
            Some(vec![1.0; n]),
        );
    }
    Ok(c)
}

/// The distinct inner knots of a clamped curve with their multiplicities.
fn inner_knots(c: &BsplineCurve) -> Vec<(f64, usize)> {
    let p = c.degree();
    let n = c.points().len();
    let mut out: Vec<(f64, usize)> = Vec::new();
    for &k in &c.knots()[p + 1..n] {
        match out.last_mut() {
            Some((v, m)) if *v == k => *m += 1,
            _ => out.push((k, 1)),
        }
    }
    out
}

/// `curves` made compatible: clamped, over `[0, 1]`, of the highest degree
/// among them, rational if any is, with one common knot vector (the union
/// of their knots, each with its highest multiplicity). Every curve keeps
/// its shape and direction; periodic curves are opened at the start of
/// their domain.
pub fn make_compatible(curves: &[BsplineCurve]) -> Result<Vec<BsplineCurve>, BsplineError> {
    if curves.is_empty() {
        return Ok(Vec::new());
    }
    let degree = curves.iter().map(|c| c.degree()).max().unwrap_or(1);
    let rational = curves.iter().any(|c| c.is_rational());
    let norm = curves
        .iter()
        .map(|c| normalised(c, 0.0, 1.0, degree, rational))
        .collect::<Result<Vec<_>, _>>()?;
    // The union of the inner knots, snapped.
    let mut merged: Vec<(f64, usize)> = Vec::new();
    for c in &norm {
        for (k, m) in inner_knots(c) {
            match merged.iter_mut().find(|(v, _)| (v - k).abs() <= KNOT_SNAP) {
                Some((_, mm)) => *mm = (*mm).max(m),
                None => merged.push((k, m)),
            }
        }
    }
    merged.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut knots = vec![0.0; degree + 1];
    for &(k, m) in &merged {
        knots.extend(std::iter::repeat_n(k, m));
    }
    knots.extend(std::iter::repeat_n(1.0, degree + 1));
    norm.iter()
        .map(|c| {
            let own = inner_knots(c);
            let mut add = Vec::new();
            for &(k, m) in &merged {
                let have = own
                    .iter()
                    .find(|(v, _)| (v - k).abs() <= KNOT_SNAP)
                    .map_or(0, |x| x.1);
                // Insert at the curve's own value so refinement snaps to it.
                let at = own
                    .iter()
                    .find(|(v, _)| (v - k).abs() <= KNOT_SNAP)
                    .map_or(k, |x| x.0);
                add.extend(std::iter::repeat_n(at, m - have));
            }
            let r = if add.is_empty() {
                c.clone()
            } else {
                c.refine_knots(&add)?
            };
            // One knot vector for all, bit for bit.
            Bspline::new(
                degree,
                knots.clone(),
                r.points().to_vec(),
                r.weights().map(|w| w.to_vec()),
            )
        })
        .collect()
}

/// The curves of a chain (each starting where the one before ends, within
/// `join`) joined into one clamped curve: curve `k` runs over
/// `[breaks[k], breaks[k + 1]]` (`breaks` increasing, one more than the
/// curves), all of the highest degree among them, rational if any is. The
/// joints are `C0` knots; the shape is unchanged.
pub fn join_chain(
    segments: &[BsplineCurve],
    breaks: &[f64],
    join: f64,
) -> Result<BsplineCurve, BsplineError> {
    if segments.is_empty() || breaks.len() != segments.len() + 1 {
        return Err(BsplineError::BadParameter);
    }
    if breaks
        .windows(2)
        .any(|w| w[1].partial_cmp(&w[0]) != Some(std::cmp::Ordering::Greater))
    {
        return Err(BsplineError::BadParameter);
    }
    let degree = segments.iter().map(|c| c.degree()).max().unwrap_or(1);
    let rational = segments.iter().any(|c| c.is_rational());
    let segs = segments
        .iter()
        .enumerate()
        .map(|(k, c)| normalised(c, breaks[k], breaks[k + 1], degree, rational))
        .collect::<Result<Vec<_>, _>>()?;
    let mut knots = vec![breaks[0]; degree + 1];
    let mut points: Vec<DVec3> = Vec::new();
    let mut weights: Vec<f64> = Vec::new();
    let mut scale = 1.0;
    for (k, c) in segs.iter().enumerate() {
        let n = c.points().len();
        if k > 0 {
            let prev = *points.last().unwrap_or(&DVec3::ZERO);
            if prev.distance(c.points()[0]) > join {
                return Err(BsplineError::BadParameter);
            }
            // Scale this curve's weights so its first weight matches the
            // last one of the curve before.
            scale = weights.last().copied().unwrap_or(1.0) / c.weight(0);
            knots.extend(std::iter::repeat_n(breaks[k], degree));
        }
        knots.extend_from_slice(&c.knots()[degree + 1..n]);
        let first = usize::from(k > 0);
        points.extend_from_slice(&c.points()[first..]);
        weights.extend((first..n).map(|i| c.weight(i) * scale));
    }
    knots.extend(std::iter::repeat_n(breaks[breaks.len() - 1], degree + 1));
    Bspline::new(degree, knots, points, rational.then_some(weights))
}
