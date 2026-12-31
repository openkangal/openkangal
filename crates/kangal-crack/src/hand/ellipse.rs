// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the formulas of all curved cracks share: the factor of the ellipse,
//! its angle, the series in the depth and the change by bending
//! (NASA TM-85793, equations 1, 2, 10, 13, 20 to 25 and 30 to 36).

use crate::crack::{Crack, Wall};
use std::f64::consts::PI;

/// The ratios of a crack and one place on its front.
pub(super) struct Ratios {
    /// Depth over length `a / c`, and the other way round.
    pub ac: f64,
    pub ca: f64,
    /// Depth over thickness `a / t`.
    pub at: f64,
    /// Sine and cosine of the angle.
    pub sin: f64,
    pub cos: f64,
}

impl Ratios {
    pub(super) fn new(crack: &Crack, wall: &Wall, angle: f64) -> Ratios {
        let (sin, cos) = angle.sin_cos();
        Ratios {
            ac: crack.depth / crack.length,
            ca: crack.length / crack.depth,
            at: (crack.depth / wall.reach(crack.shape)).min(1.0),
            sin,
            cos,
        }
    }

    /// Longer than deep?
    pub(super) fn is_flat(&self) -> bool {
        self.ac <= 1.0
    }

    /// `a / c` or `c / a`, whichever is below 1.
    fn below_one(&self) -> f64 {
        self.ac.min(self.ca)
    }

    /// `sqrt(pi a / Q)`, `Q` the square of the complete elliptic integral of
    /// the second kind.
    pub(super) fn root(&self, depth: f64) -> f64 {
        let q = 1.0 + 1.464 * self.below_one().powf(1.65);
        (PI * depth / q).sqrt()
    }

    /// `f_phi`, the change along an ellipse in an endless body.
    pub(super) fn turn(&self) -> f64 {
        let (sin, cos) = (self.sin.powi(2), self.cos.powi(2));
        match self.is_flat() {
            true => self.ac.powi(2) * cos + sin,
            false => self.ca.powi(2) * sin + cos,
        }
        .powf(0.25)
    }

    /// `M1 + M2 (a/t)² + M3 (a/t)⁴`.
    pub(super) fn series(&self, m: [f64; 3]) -> f64 {
        let square = self.at.powi(2);
        m[0] + square * (m[1] + square * m[2])
    }

    /// `H1 + (H2 - H1) sin^p`.
    pub(super) fn between(&self, h1: f64, h2: f64, p: f64) -> f64 {
        h1 + (h2 - h1) * self.sin.powf(p)
    }

    /// The factor on the bending stress of a crack at a face, `base` the
    /// first number of `G22`.
    pub(super) fn bending(&self, base: f64) -> f64 {
        let at = self.at;
        let ratio = self.below_one();
        let (middle, last) = (ratio.powf(0.75), ratio.powf(1.5));
        let p = 0.2 + ratio + 0.6 * at;
        let (h1, g21, g22) = if self.is_flat() {
            (
                1.0 - 0.34 * at - 0.11 * ratio * at,
                -1.22 - 0.12 * ratio,
                base - 1.05 * middle + 0.47 * last,
            )
        } else {
            let g11 = -0.04 - 0.41 * ratio;
            let g12 = 0.55 - 1.93 * middle + 1.38 * last;
            (
                1.0 + g11 * at + g12 * at * at,
                -2.11 + 0.77 * ratio,
                base - 0.72 * middle + 0.14 * last,
            )
        };
        self.between(h1, 1.0 + g21 * at + g22 * at * at, p)
    }
}

/// The secant of `angle`, large but finite where the wall is used up.
pub(super) fn secant(angle: f64) -> f64 {
    1.0 / angle.cos().max(1e-9)
}
