// SPDX-License-Identifier: AGPL-3.0-or-later
//! A boundary of a surface made to continue that of another one, G0 to G3
//! (docs/design/freeform-core.md §2): as many rows of control points as there
//! are orders and one more are set from the cross derivatives of the target
//! (Hoschek and Lasser, *Fundamentals of Computer Aided Geometric Design*).

use super::refine::find_span;
use super::shape::{
    basis_ders_n, end_points, hom_of, net_lines, polygon_length, span_mids, surface_from_lines,
    uniform, Hom, ShapeError, Side, MAX_SURFACE_ORDER,
};
use super::{make_compatible, BsplineCurve, BsplineSurface};
use glam::{DVec2, DVec3};

/// The surface turned so `side` is its u-min boundary.
fn to_umin(s: &BsplineSurface, side: Side) -> BsplineSurface {
    match side {
        Side::UMin => s.clone(),
        Side::UMax => s.reversed(0),
        Side::VMin => s.transposed(),
        Side::VMax => s.transposed().reversed(0),
    }
}

/// The inverse of [`to_umin`].
fn from_umin(s: &BsplineSurface, side: Side) -> BsplineSurface {
    match side {
        Side::UMin => s.clone(),
        Side::UMax => s.reversed(0),
        Side::VMin => s.transposed(),
        Side::VMax => s.reversed(0).transposed(),
    }
}

/// The surface turned so `side` is its u-max boundary.
pub(super) fn to_umax(s: &BsplineSurface, side: Side) -> BsplineSurface {
    match side {
        Side::UMax => s.clone(),
        Side::UMin => s.reversed(0),
        Side::VMax => s.transposed(),
        Side::VMin => s.transposed().reversed(0),
    }
}

/// The control lines of `s` along `dir` as non-rational curves.
fn line_curves(s: &BsplineSurface, dir: usize) -> Result<Vec<BsplineCurve>, ShapeError> {
    let p = s.degree()[dir];
    let k = s.knots(dir).to_vec();
    net_lines(s, dir)
        .into_iter()
        .map(|l| {
            let pts = l.iter().map(|h| DVec3::new(h[0], h[1], h[2])).collect();
            Ok(BsplineCurve::new(p, k.clone(), pts, None)?)
        })
        .collect()
}

/// The surface of non-rational control lines along `dir` (all of one degree
/// and knot vector).
fn from_line_curves(
    s: &BsplineSurface,
    dir: usize,
    lines: &[BsplineCurve],
) -> Result<BsplineSurface, ShapeError> {
    let first = lines.first().ok_or(ShapeError::Degenerate)?;
    let hl: Vec<Vec<Hom>> = lines
        .iter()
        .map(|c| c.points().iter().map(|&p| hom_of(p, 1.0)).collect())
        .collect();
    surface_from_lines(s, dir, first.degree(), first.knots().to_vec(), &hl)
}

/// `surface` with its `side` boundary made to meet `target`'s `target_side`
/// boundary with continuity `order` (0..=3, G0–G3). Both boundaries are
/// untrimmed iso-boundaries; their directions are matched end to end (the
/// nearer pairing of corners). The surface is made compatible with the
/// target along the edge (common degree and knots), its degree across is
/// raised to `order` and knots are inserted until there are `order + 1` rows
/// to move (`2·(order + 1)` with `keep_opposite`, which leaves the opposite
/// boundary and its cross derivatives unchanged). The first `order + 1` rows
/// are then set so the cross derivatives along the edge are `λᵏ` times the
/// target's (outward from the target, into the surface), `λ` keeping the
/// surface's mean cross speed. Rational and periodic surfaces are refused.
pub fn match_surface_edge(
    surface: &BsplineSurface,
    side: Side,
    target: &BsplineSurface,
    target_side: Side,
    order: usize,
    keep_opposite: bool,
) -> Result<BsplineSurface, ShapeError> {
    match_surface_edge_on(
        surface,
        side,
        target,
        target_side,
        None,
        order,
        keep_opposite,
    )
}

/// [`match_surface_edge`] onto a part of the target's boundary: with `on`,
/// the two points are projected onto the target's boundary and the edge is
/// matched to the stretch between their projections only (the target's
/// cross derivatives cut to it). Used for projected ends (the
/// surface's own corners projected onto a longer target) and for a target
/// face trimmed elsewhere whose picked edge is only part of an
/// iso-boundary. Projections that meet in one point are refused as a
/// degenerate target.
pub fn match_surface_edge_on(
    surface: &BsplineSurface,
    side: Side,
    target: &BsplineSurface,
    target_side: Side,
    on: Option<[DVec3; 2]>,
    order: usize,
    keep_opposite: bool,
) -> Result<BsplineSurface, ShapeError> {
    if order > MAX_SURFACE_ORDER {
        return Err(ShapeError::BadOrder {
            order,
            max: MAX_SURFACE_ORDER,
        });
    }
    if surface.weights().is_some() || target.weights().is_some() {
        return Err(ShapeError::Rational);
    }
    if surface
        .periodic()
        .iter()
        .chain(target.periodic().iter())
        .any(|&b| b)
    {
        return Err(ShapeError::Periodic);
    }
    let s = to_umin(surface, side);
    let t = to_umax(target, target_side);
    // The target's cross derivatives along its edge, as curves over its v.
    let pt = t.degree()[0];
    let [nut, nvt] = t.count();
    let kut = t.knots(0);
    let ub = kut[nut];
    let span = find_span(kut, pt, nut, ub);
    let bt = basis_ders_n(kut, pt, span, ub, order);
    let mut targets = Vec::with_capacity(order + 1);
    for row in bt.iter().take(order + 1) {
        let pts: Vec<DVec3> = (0..nvt)
            .map(|j| {
                (0..=pt)
                    .map(|r| t.point(span - pt + r, j) * row[r])
                    .fold(DVec3::ZERO, |acc, v| acc + v)
            })
            .collect();
        targets.push(BsplineCurve::new(
            t.degree()[1],
            t.knots(1).to_vec(),
            pts,
            None,
        )?);
    }
    if let Some([a, b]) = on {
        let (ta, _) = targets[0].closest(a);
        let (tb, _) = targets[0].closest(b);
        let [d0, d1] = targets[0].domain();
        let (lo, hi) = (ta.min(tb), ta.max(tb));
        if !(hi - lo > 1e-9 * (d1 - d0)) {
            return Err(ShapeError::DegenerateTarget);
        }
        if lo > d0 || hi < d1 {
            targets = targets
                .iter()
                .map(|c| c.segment(lo, hi))
                .collect::<Result<Vec<_>, _>>()?;
        }
    }
    // Pair the edge ends.
    let [du, dv] = s.domain();
    let e0 = s.eval(DVec2::new(du[0], dv[0]));
    let e1 = s.eval(DVec2::new(du[0], dv[1]));
    let (t0, t1) = (targets[0].start(), targets[0].end());
    if e0.distance(t1) + e1.distance(t0) < e0.distance(t0) + e1.distance(t1) {
        targets = targets.iter().map(|c| c.reversed()).collect();
    }
    // One v space for the surface's rows and the target curves.
    let rows = line_curves(&s, 1)?;
    let mut all = targets.clone();
    all.extend(rows);
    let all = make_compatible(&all)?
        .into_iter()
        .map(|c| c.reparametrized(dv[0], dv[1]))
        .collect::<Result<Vec<_>, _>>()?;
    let (targets, rows) = all.split_at(order + 1);
    let mut s = from_line_curves(&s, 1, rows)?;
    // Enough degree and rows across.
    let need = (order + 1) * if keep_opposite { 2 } else { 1 };
    if s.degree()[0] < order || s.count()[0] < need {
        let mut cols = line_curves(&s, 0)?;
        if s.degree()[0] < order {
            let up = order - s.degree()[0];
            cols = cols
                .iter()
                .map(|c| c.elevate(up))
                .collect::<Result<Vec<_>, _>>()?;
        }
        let mut guard = 0;
        while cols[0].points().len() < need {
            guard += 1;
            if guard > 8 {
                return Err(ShapeError::Degenerate);
            }
            let mids = span_mids(&cols[0].breaks());
            cols = cols
                .iter()
                .map(|c| c.refine_knots(&mids))
                .collect::<Result<Vec<_>, _>>()?;
        }
        s = from_line_curves(&s, 0, &cols)?;
    }
    // The scale of the cross derivatives.
    let ps = s.degree()[0];
    let [nu, nv] = s.count();
    let mut lam = 1.0;
    if order >= 1 {
        let vs = uniform(dv[0], dv[1], 9);
        let mean = |f: &dyn Fn(f64) -> f64| vs.iter().map(|&v| f(v)).sum::<f64>() / 9.0;
        let ts = mean(&|v| targets[1].eval(v).length());
        if !(ts > 0.0) || !ts.is_finite() {
            return Err(ShapeError::DegenerateTarget);
        }
        let mut ss = mean(&|v| s.d1(DVec2::new(du[0], v))[0].length());
        if !(ss > 1e-12 * ts) {
            let cols = line_curves(&s, 0)?;
            ss = cols.iter().map(|c| polygon_length(c.points())).sum::<f64>()
                / (cols.len() as f64 * (du[1] - du[0]));
        }
        if !(ss > 0.0) {
            return Err(ShapeError::Degenerate);
        }
        lam = ss / ts;
    }
    let ku = s.knots(0).to_vec();
    let mut pts = s.points().to_vec();
    for j in 0..nv {
        let mut f = 1.0;
        let ders: Vec<DVec3> = (0..=order)
            .map(|k| {
                let d = targets[k].points()[j] * f;
                f *= lam;
                d
            })
            .collect();
        for (i, q) in end_points(&ku, ps, nu, false, &ders) {
            pts[i * nv + j] = q;
        }
    }
    if pts.iter().any(|q| !q.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    let m = BsplineSurface::new(s.degree(), [ku, s.knots(1).to_vec()], [nu, nv], pts, None)?;
    Ok(from_umin(&m, side))
}
