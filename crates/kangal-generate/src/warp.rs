// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells whose size follows a field.
//!
//! A pattern with the period `cell` read at `q(p)` instead of `p` has cells
//! of `cell / |∇q|`. Dividing `p` by the wanted size does not do: where the
//! size changes, that map tears and shears the cells, the more the farther
//! from the origin. Here the three parts of `q` are the functions whose
//! slopes come nearest to the wanted ones, `(cell / size) e`, over the whole
//! region (least squares: a Poisson equation for each). Where the wanted
//! slopes cannot all be had, the cells are a little sheared or off their
//! size, and [`WarpFit`] says by how much.

use glam::{DMat3, DVec3};
use kangal_implicit::eval::{IntervalEval, PointEval};
use kangal_implicit::interval::Interval;
use kangal_implicit::{DistanceKind, DistanceLeaf, Tape};
use kangal_voxel::{threads, Dense, Frame, Range, Smooth, Smoothness};
use std::fmt;

/// A pattern with cells of changing size, as a leaf of an expression. Its
/// value is the pattern's, scaled back to lengths in space: the wall of a
/// sheet or the radius of a strut grows with its cell.
#[derive(Debug)]
pub struct Warp {
    name: String,
    pattern: Tape,
    /// `q − p · mean slope` for each part, so that the grids hold small
    /// numbers.
    rest: [Dense<f32>; 3],
    ranges: [Range; 3],
    slope: f64,
    /// The size of a cell over that of the pattern.
    scale: Dense<f32>,
    scale_range: Range,
}

/// How well the cells follow the wanted sizes, over the region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarpFit {
    /// The mean and the largest difference of a cell's side from the wanted
    /// size, as a part of it.
    pub off: [f64; 2],
    /// The largest angle by which two sides of a cell are not square,
    /// degrees.
    pub skew: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WarpError {
    /// A wanted size is no positive number.
    Size,
    Stopped,
}

impl fmt::Display for WarpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WarpError::Size => write!(f, "a cell size must be a positive number"),
            WarpError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for WarpError {}

impl Warp {
    /// `pattern` repeats with the period `cell` along x, y and z; `sizes`
    /// is the wanted period in every voxel, `region` the voxels that count
    /// in the fit.
    pub fn new(
        name: impl Into<String>,
        pattern: Tape,
        cell: f64,
        sizes: &Dense<f32>,
        region: impl Fn(usize) -> bool,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Warp, WarpFit), WarpError> {
        let good = |s: &f32| s.is_finite() && *s > 0.0;
        if !(cell.is_finite() && cell > 0.0 && sizes.values().iter().all(good)) {
            return Err(WarpError::Size);
        }
        let frame = *sizes.frame();
        let wanted: Vec<f64> = sizes
            .values()
            .iter()
            .map(|s| cell / f64::from(*s))
            .collect();
        let slope = wanted.iter().sum::<f64>() / wanted.len() as f64;
        let mut parts = Vec::with_capacity(3);
        for axis in 0..3 {
            let own = potential(&frame, axis, &wanted, slope, stopped)?;
            parts.push(Dense::new(frame, own));
        }
        let rest: [Dense<f32>; 3] = parts.try_into().expect("three parts");
        let scale = sizes.map(|s| (f64::from(s) / cell) as f32);
        let own = Warp {
            name: name.into(),
            pattern,
            ranges: [0, 1, 2].map(|a| Range::of(&rest[a])),
            rest,
            slope,
            scale_range: Range::of(&scale),
            scale,
        };
        let fit = own.fit(&wanted, region);
        Ok((own, fit))
    }

    /// Where the pattern is read for `p`.
    pub fn place(&self, p: DVec3) -> DVec3 {
        let own = |a: usize| Smooth::new(&self.rest[a], Smoothness::Cubic).value(p);
        p * self.slope + DVec3::new(own(0), own(1), own(2))
    }

    /// The slopes of the three parts, as rows.
    fn slopes(&self, p: DVec3) -> [DVec3; 3] {
        [0, 1, 2].map(|a| {
            let rest = Smooth::new(&self.rest[a], Smoothness::Cubic)
                .value_gradient(p)
                .1;
            rest + DVec3::AXES[a] * self.slope
        })
    }

    fn fit(&self, wanted: &[f64], region: impl Fn(usize) -> bool) -> WarpFit {
        let frame = self.scale.frame();
        let (mut sum, mut count, mut most, mut skew) = (0.0, 0.0, 0.0f64, 0.0f64);
        for (e, wanted) in wanted.iter().enumerate().filter(|(e, _)| region(*e)) {
            // The sides of a cell in space are the columns of the inverse.
            let rows = self.slopes(frame.centre(frame.cube(e)));
            let back = DMat3::from_cols(rows[0], rows[1], rows[2])
                .transpose()
                .inverse();
            for a in 0..3 {
                let side = back.col(a);
                let off = (side.length() * wanted - 1.0).abs();
                sum += off;
                count += 1.0;
                most = most.max(off);
                let next = back.col((a + 1) % 3);
                let between = side.normalize().dot(next.normalize()).clamp(-1.0, 1.0);
                skew = skew.max(between.asin().abs().to_degrees());
            }
        }
        WarpFit {
            off: [if count > 0.0 { sum / count } else { 0.0 }, most],
            skew,
        }
    }
}

/// The part of `q` along `axis` less `slope · x`: the `f` with
/// `Σ (∇f − (wanted − slope) e)²` least, between the middles of the voxels.
fn potential(
    frame: &Frame,
    axis: usize,
    wanted: &[f64],
    slope: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f32>, WarpError> {
    let [nx, ny, nz] = frame.dims;
    let step = [1, nx, nx * ny];
    let place = |e: usize, a: usize| [e % nx, e / nx % ny, e / (nx * ny)][a];
    // The right side: what flows in from the edges between the middles.
    let mut r = vec![0.0; wanted.len()];
    for e in 0..wanted.len() {
        if place(e, axis) + 1 < frame.dims[axis] {
            let other = e + step[axis];
            let flow = (0.5 * (wanted[e] + wanted[other]) - slope) * frame.cell;
            r[other] += flow;
            r[e] -= flow;
        }
    }
    // Edges at a middle.
    let edges = |e: usize| -> f64 {
        (0..3)
            .map(|a| {
                let n = place(e, a);
                f64::from(u8::from(n > 0)) + f64::from(u8::from(n + 1 < frame.dims[a]))
            })
            .sum()
    };
    let apply = |x: &[f64], y: &mut [f64]| {
        threads::pieces(y, nx * ny, |k, layer| {
            for (n, y) in layer.iter_mut().enumerate() {
                let e = n + k * nx * ny;
                let mut sum = 0.0;
                for a in 0..3 {
                    let at = place(e, a);
                    if at > 0 {
                        sum += x[e] - x[e - step[a]];
                    }
                    if at + 1 < frame.dims[a] {
                        sum += x[e] - x[e + step[a]];
                    }
                }
                *y = sum;
            }
        });
    };
    let dot = |a: &[f64], b: &[f64]| {
        threads::sum(a.len(), |r| {
            a[r.clone()].iter().zip(&b[r]).map(|(a, b)| a * b).sum()
        })
    };
    let diagonal: Vec<f64> = (0..wanted.len()).map(|e| edges(e).max(1.0)).collect();
    let over = |r: &[f64]| -> Vec<f64> { r.iter().zip(&diagonal).map(|(r, d)| r / d).collect() };
    let mut x = vec![0.0; r.len()];
    let whole = dot(&r, &r).sqrt();
    // All sizes the same but for rounding: nothing to do.
    if whole <= 1e-9 * frame.cell * slope * (r.len() as f64).sqrt() {
        return Ok(vec![0.0; r.len()]);
    }
    let mut z = over(&r);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut y = vec![0.0; r.len()];
    for _ in 0..20 * (nx + ny + nz) {
        if stopped() {
            return Err(WarpError::Stopped);
        }
        if dot(&r, &r).sqrt() < 1e-6 * whole {
            break;
        }
        apply(&p, &mut y);
        let way = rz / dot(&p, &y);
        for i in 0..r.len() {
            x[i] += way * p[i];
            r[i] -= way * y[i];
        }
        z = over(&r);
        let next = dot(&r, &z);
        let keep = next / rz;
        rz = next;
        for (p, z) in p.iter_mut().zip(&z) {
            *p = z + keep * *p;
        }
    }
    Ok(x.into_iter().map(|v| v as f32).collect())
}

impl DistanceLeaf for Warp {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Field
    }

    fn eval(&self, p: DVec3) -> f64 {
        let scale = Smooth::new(&self.scale, Smoothness::Cubic).value(p);
        scale * PointEval::new().eval(&self.pattern, self.place(p))
    }

    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        // The stored values around the box bound each part in it.
        let reach = |g: &Dense<f32>, r: &Range| {
            let (a, b) = Smooth::new(g, Smoothness::Cubic).reach(lo, hi);
            r.over(a, b).map(f64::from)
        };
        let own = [0, 1, 2].map(|a| reach(&self.rest[a], &self.ranges[a]));
        let slack = 1e-9 * (1.0 + (lo.abs().max(hi.abs())).max_element() * self.slope);
        let end = |n: usize| DVec3::new(own[0][n], own[1][n], own[2][n]);
        let low = lo * self.slope + end(0) - DVec3::splat(slack);
        let high = hi * self.slope + end(1) + DVec3::splat(slack);
        let pattern = IntervalEval::new().eval(&self.pattern, low, high);
        let [a, b] = reach(&self.scale, &self.scale_range);
        pattern.mul(Interval::new(a * (1.0 - 1e-9), b * (1.0 + 1e-9)))
    }
}
