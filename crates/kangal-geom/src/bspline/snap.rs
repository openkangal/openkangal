// SPDX-License-Identifier: AGPL-3.0-or-later
//! Snapping a side of a surface onto a curve (docs/design/join.md, "Merging
//! distance"): the control row of one side of a clamped surface moved so
//! that the side runs along a target within a small fraction of the
//! modelling tolerance. Join uses it to close gaps up to the merging
//! distance between free-form faces and their neighbours, and fitted
//! surfaces (Fill through a point, Blend) to run exactly along the curves
//! they were built from.
//!
//! Only the side's own control row moves, so the surface changes within
//! one knot span of the side and by no more than the largest move of a
//! control point (the convex hull property).

use super::refine::{find_span, solve};
use super::{basis_values, BsplineSurface, SurfaceError};
use crate::tol;
use glam::DVec3;

/// How close the snapped side must come to its target: well inside the
/// modelling tolerance, so the side's edges may take the target's curve.
pub const SNAP_TOLERANCE: f64 = 0.1 * tol::LINEAR;

/// Knot refinements tried when the side's basis is too coarse for the
/// target.
const REFINEMENTS: usize = 4;

/// Samples per knot span of the side.
const PER_SPAN: usize = 8;

/// A side of a surface: the parameter of direction `dir` at the start
/// (`end` false) or end of its domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchSide {
    pub dir: usize,
    pub end: bool,
}

/// A snapped surface and how far its control points moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
    pub surface: BsplineSurface,
    /// The largest move of a control point: the surface moved no more.
    pub moved: f64,
    /// The largest distance left between the side and its target.
    pub residual: f64,
}

impl BsplineSurface {
    /// The control index of point `j` along side `side`.
    fn side_index(&self, side: PatchSide, j: usize) -> usize {
        let nv = self.count()[1];
        let i = if side.end {
            self.count()[side.dir] - 1
        } else {
            0
        };
        match side.dir {
            0 => i * nv + j,
            _ => j * nv + i,
        }
    }

    /// The same surface on other control points (same count).
    fn with_points(&self, points: Vec<DVec3>) -> Option<BsplineSurface> {
        BsplineSurface::new(
            self.degree(),
            [self.knots(0).to_vec(), self.knots(1).to_vec()],
            self.count(),
            points,
            self.weights().map(<[f64]>::to_vec),
        )
        .ok()
    }

    /// The control point at corner `[a, b]` (`a`: the end of `u`, `b`:
    /// the end of `v`) moved to `to`. `None` for a periodic surface.
    pub fn with_corner(&self, corner: [bool; 2], to: DVec3) -> Option<BsplineSurface> {
        if self.periodic() != [false, false] {
            return None;
        }
        let [nu, nv] = self.count();
        let i = if corner[0] { nu - 1 } else { 0 };
        let j = if corner[1] { nv - 1 } else { 0 };
        let mut points = self.points().to_vec();
        points[i * nv + j] = to;
        self.with_points(points)
    }

    /// The surface with side `side` moved onto `target` (a point of the
    /// side to its place on the target), its two corners staying where
    /// they are: the inner control points of the side's row by least
    /// squares over samples of the side, the row's knots refined while the
    /// basis cannot follow the target within [`SNAP_TOLERANCE`]. `None`
    /// for a periodic surface, or when the target cannot be followed.
    pub fn snap_side(&self, side: PatchSide, target: &dyn Fn(DVec3) -> DVec3) -> Option<Snapped> {
        if self.periodic() != [false, false] {
            return None;
        }
        let mut base = self.clone();
        for _ in 0..=REFINEMENTS {
            let made = base.snap_once(side, target)?;
            if made.residual <= SNAP_TOLERANCE {
                return Some(made);
            }
            base = base.refined(1 - side.dir).ok()?;
        }
        None
    }

    /// [`Self::snap_side`] for a target to be met to `within` only: the
    /// first try, or one with the knots halved, whichever comes that near.
    pub fn snap_side_near(
        &self,
        side: PatchSide,
        target: &dyn Fn(DVec3) -> DVec3,
        within: f64,
    ) -> Option<Snapped> {
        if self.periodic() != [false, false] {
            return None;
        }
        let first = self.snap_once(side, target)?;
        if first.residual <= SNAP_TOLERANCE {
            return Some(first);
        }
        let finer = self.refined(1 - side.dir).ok()?.snap_once(side, target);
        [Some(first), finer]
            .into_iter()
            .flatten()
            .filter(|s| s.residual <= within)
            .min_by(|a, b| a.residual.total_cmp(&b.residual))
    }

    /// Every knot span of direction `dir` halved.
    fn refined(&self, dir: usize) -> Result<BsplineSurface, SurfaceError> {
        let mut knots = self.knots(dir).to_vec();
        knots.dedup();
        let mut out = self.clone();
        for w in knots.windows(2) {
            if w[1] - w[0] > 1e-9 * (1.0 + w[1].abs()) {
                out = out.insert_knot(dir, 0.5 * (w[0] + w[1]), 1)?;
            }
        }
        Ok(out)
    }

    fn snap_once(&self, side: PatchSide, target: &dyn Fn(DVec3) -> DVec3) -> Option<Snapped> {
        let other = 1 - side.dir;
        let p = self.degree()[other];
        let n = self.count()[other];
        if n < 2 {
            return None;
        }
        let knots = self.knots(other);
        let at = self.domain()[side.dir][usize::from(side.end)];
        let row: Vec<usize> = (0..n).map(|j| self.side_index(side, j)).collect();
        let w: Vec<f64> = row.iter().map(|&k| self.weight(k)).collect();
        // The rational basis of the side at `t`: (first index, values).
        let basis = |t: f64| -> (usize, Vec<f64>) {
            let span = find_span(knots, p, n, t);
            let b = basis_values(knots, p, span, t);
            let first = span - p;
            let mut vals: Vec<f64> = (0..=p).map(|r| b[r] * w[first + r]).collect();
            let sum: f64 = vals.iter().sum();
            for v in &mut vals {
                *v /= sum;
            }
            (first, vals)
        };
        let side_point = |s: &BsplineSurface, t: f64| {
            let uv = if side.dir == 0 {
                glam::DVec2::new(at, t)
            } else {
                glam::DVec2::new(t, at)
            };
            s.eval(uv)
        };
        let mut params: Vec<f64> = Vec::new();
        let mut distinct = knots[p..=n].to_vec();
        distinct.dedup();
        for k in distinct.windows(2) {
            for r in 0..PER_SPAN {
                params.push(k[0] + (k[1] - k[0]) * r as f64 / PER_SPAN as f64);
            }
        }
        params.push(knots[n]);
        // Interior unknowns 1..n-1; the corners stay.
        let m = n - 2;
        let mut points = self.points().to_vec();
        if m > 0 {
            let mut ata = vec![vec![0.0; m]; m];
            let mut atb = vec![[0.0; 4]; m];
            for &t in &params {
                let here = side_point(self, t);
                let d = target(here) - here;
                let (first, vals) = basis(t);
                for (r, &a) in vals.iter().enumerate() {
                    let j = first + r;
                    if j == 0 || j == n - 1 {
                        continue;
                    }
                    for (r2, &b) in vals.iter().enumerate() {
                        let j2 = first + r2;
                        if j2 == 0 || j2 == n - 1 {
                            continue;
                        }
                        ata[j - 1][j2 - 1] += a * b;
                    }
                    atb[j - 1][0] += a * d.x;
                    atb[j - 1][1] += a * d.y;
                    atb[j - 1][2] += a * d.z;
                }
            }
            // A light ridge keeps rows the samples hardly see in place.
            let scale = (0..m).map(|i| ata[i][i]).fold(0.0, f64::max).max(1e-300);
            for (i, row) in ata.iter_mut().enumerate() {
                row[i] += 1e-12 * scale;
            }
            let delta = solve(ata, atb).ok()?;
            for (j, d) in delta.iter().enumerate() {
                points[row[j + 1]] += DVec3::new(d[0], d[1], d[2]);
            }
        }
        let moved = row
            .iter()
            .map(|&k| points[k].distance(self.points()[k]))
            .fold(0.0, f64::max);
        let surface = self.with_points(points)?;
        let mut residual: f64 = 0.0;
        for k in 0..params.len().saturating_sub(1) {
            for f in [0.0, 0.5] {
                let t = params[k] + (params[k + 1] - params[k]) * f;
                let q = side_point(&surface, t);
                residual = residual.max(target(q).distance(q));
            }
        }
        Some(Snapped {
            surface,
            moved,
            residual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::BsplineCurve;
    use glam::DVec2;

    /// A bicubic patch over the square `[0, 10]²` in z = 0, 5 x 5 points.
    fn flat() -> BsplineSurface {
        let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
        let mut points = Vec::new();
        for i in 0..5 {
            for j in 0..5 {
                points.push(DVec3::new(2.5 * i as f64, 2.5 * j as f64, 0.0));
            }
        }
        BsplineSurface::new([3, 3], [knots.clone(), knots], [5, 5], points, None).unwrap()
    }

    /// The side v = 0 snapped onto a circle arc lying 1e-4 above it (a
    /// rational curve the cubic basis only approximates): it follows the
    /// arc within the snap tolerance, the far side does not move, and the
    /// surface moves by about the gap.
    #[test]
    fn a_side_follows_a_nearby_arc() {
        let s = flat();
        // A very flat arc from (0,0) to (10,0) bulging 1e-4 in z.
        let sag: f64 = 1e-4;
        let r = (25.0 + sag * sag) / (2.0 * sag);
        let half = (5.0 / r).asin();
        let arc = BsplineCurve::circle_arc(
            DVec3::new(5.0, 0.0, sag - r),
            DVec3::Z,
            DVec3::X,
            r,
            -half,
            half,
        )
        .unwrap();
        let target = |p: DVec3| arc.closest(p).1;
        let side = PatchSide { dir: 1, end: false };
        let snapped = s.snap_side(side, &target).unwrap();
        assert!(snapped.residual <= SNAP_TOLERANCE, "{}", snapped.residual);
        assert!(snapped.moved < 2.0 * sag, "{}", snapped.moved);
        for k in 0..=20 {
            let u = k as f64 / 20.0;
            let p = snapped.surface.eval(DVec2::new(u, 0.0));
            assert!(target(p).distance(p) <= SNAP_TOLERANCE);
            let far = snapped.surface.eval(DVec2::new(u, 1.0));
            assert!(far.distance(s.eval(DVec2::new(u, 1.0))) < 1e-12);
        }
        // The corners stay.
        assert_eq!(
            snapped.surface.eval(DVec2::new(0.0, 0.0)),
            s.eval(DVec2::new(0.0, 0.0))
        );
    }
}
