// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value between the middles of the cubes.
//!
//! Both rules are sums of the values around a point with weights that are
//! never negative and add up to one, so what they give lies between the
//! least and the greatest of those values ([`Smooth::reach`]). The cubic
//! rule is the uniform B-spline with the values as its control points: twice
//! continuously differentiable, true to linear fields (a flat face stays
//! where it is) and a slight average of all others.

use crate::Frame;
use glam::DVec3;

/// Values on a grid, however they are held.
pub trait Samples {
    fn frame(&self) -> &Frame;
    fn value(&self, at: [usize; 3]) -> f32;
}

/// The rule between the middles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Smoothness {
    /// Straight between the eight nearest middles.
    Linear,
    /// Cubic splines over the 64 nearest.
    #[default]
    Cubic,
}

/// Reads a grid between its middles. Outside the grid the value of the
/// nearest place inside is given.
#[derive(Clone, Copy, Debug)]
pub struct Smooth<'a, S> {
    pub samples: &'a S,
    pub rule: Smoothness,
}

/// Four weights and their slopes along one axis, and the first cube.
struct Axis {
    first: isize,
    count: usize,
    weight: [f64; 4],
    slope: [f64; 4],
}

fn axis(rule: Smoothness, x: f64) -> Axis {
    let base = x.floor();
    let t = x - base;
    match rule {
        Smoothness::Linear => Axis {
            first: base as isize,
            count: 2,
            weight: [1.0 - t, t, 0.0, 0.0],
            slope: [-1.0, 1.0, 0.0, 0.0],
        },
        Smoothness::Cubic => {
            let s = 1.0 - t;
            Axis {
                first: base as isize - 1,
                count: 4,
                weight: [
                    s * s * s / 6.0,
                    (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0,
                    (3.0 * s * s * s - 6.0 * s * s + 4.0) / 6.0,
                    t * t * t / 6.0,
                ],
                slope: [
                    -0.5 * s * s,
                    1.5 * t * t - 2.0 * t,
                    -1.5 * s * s + 2.0 * s,
                    0.5 * t * t,
                ],
            }
        }
    }
}

fn hold(i: isize, n: usize) -> usize {
    i.clamp(0, n as isize - 1) as usize
}

impl<'a, S: Samples> Smooth<'a, S> {
    pub fn new(samples: &'a S, rule: Smoothness) -> Smooth<'a, S> {
        Smooth { samples, rule }
    }

    /// `p` moved into the box of the middles.
    fn inside(&self, p: DVec3) -> DVec3 {
        let dims = self.samples.frame().dims;
        let last = DVec3::new(
            dims[0] as f64 - 1.0,
            dims[1] as f64 - 1.0,
            dims[2] as f64 - 1.0,
        );
        self.samples.frame().local(p).clamp(DVec3::ZERO, last)
    }

    pub fn value(&self, p: DVec3) -> f64 {
        self.value_gradient(p).0
    }

    /// The value and how it changes along x, y and z.
    pub fn value_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let q = self.inside(p);
        let dims = self.samples.frame().dims;
        let axes = [q.x, q.y, q.z].map(|x| axis(self.rule, x));
        let at = |a: usize, n: usize| hold(axes[a].first + n as isize, dims[a]);
        let (mut value, mut slope) = (0.0, DVec3::ZERO);
        for kz in 0..axes[2].count {
            let k = at(2, kz);
            let (wz, sz) = (axes[2].weight[kz], axes[2].slope[kz]);
            for ky in 0..axes[1].count {
                let j = at(1, ky);
                let (wy, sy) = (axes[1].weight[ky], axes[1].slope[ky]);
                let (mut row, mut row_slope) = (0.0, 0.0);
                for kx in 0..axes[0].count {
                    let v = f64::from(self.samples.value([at(0, kx), j, k]));
                    row += axes[0].weight[kx] * v;
                    row_slope += axes[0].slope[kx] * v;
                }
                value += wy * wz * row;
                slope += DVec3::new(wy * wz * row_slope, sy * wz * row, wy * sz * row);
            }
        }
        (value, slope / self.samples.frame().cell)
    }

    /// The first and the last cube whose values count anywhere in the box
    /// `[lo, hi]`.
    pub fn reach(&self, lo: DVec3, hi: DVec3) -> ([usize; 3], [usize; 3]) {
        let dims = self.samples.frame().dims;
        let (lo, hi) = (self.inside(lo), self.inside(hi));
        let (before, after) = match self.rule {
            Smoothness::Linear => (0, 1),
            Smoothness::Cubic => (1, 2),
        };
        // A hair wider, for points that round to the other side.
        let first = |x: f64, n| hold((x - 1e-9 * (1.0 + x)).floor() as isize - before, n);
        let last = |x: f64, n| hold((x + 1e-9 * (1.0 + x)).floor() as isize + after, n);
        (
            [
                first(lo.x, dims[0]),
                first(lo.y, dims[1]),
                first(lo.z, dims[2]),
            ],
            [
                last(hi.x, dims[0]),
                last(hi.y, dims[1]),
                last(hi.z, dims[2]),
            ],
        )
    }
}
