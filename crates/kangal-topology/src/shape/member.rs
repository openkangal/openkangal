// SPDX-License-Identifier: AGPL-3.0-or-later
//! The least thickness of members and gaps.
//!
//! The density of a voxel is a mean over its neighbourhood, weighted by a
//! cone (Bruns and Tortorelli 2001; Bourdin 2001), then made nearly 0 or 1
//! by a smooth step (Guest, Prévost and Belytschko 2004). Designing the part
//! with the step set high (eroded) and filling the volume with it set low
//! (dilated) leaves no member or gap in the part between that is thinner
//! than a length tied to the cone (Wang, Lazarov and Sigmund, "On projection
//! methods, convergence and robust formulations in topology optimization",
//! 2011).

use crate::problem::{Cell, Shape};
use kangal_voxel::blur::Cone;
use kangal_voxel::Frame;

/// The level of the step for the three forms of the part.
pub(crate) const ERODED: f64 = 0.75;
pub(crate) const MIDDLE: f64 = 0.5;
pub(crate) const DILATED: f64 = 0.25;

/// The cone's radius for a member of thickness 1. For a slab the mean in
/// its middle, `2 s − 2 s³ + s⁴` for a slab of `2 s` radii, reaches 0.75 at 0.885
/// radii.
const RADIUS: f64 = 1.13;

pub(crate) struct Member {
    cone: Cone,
    /// Voxels that take part in means: all but the empty ones.
    there: Vec<f32>,
    /// One over the sum of the weights around each.
    part: Vec<f32>,
}

impl Member {
    pub fn new(frame: &Frame, cells: &[Cell], shape: &Shape) -> Member {
        let radius = if shape.crisp {
            RADIUS * shape.member
        } else {
            shape.member
        };
        let cone = Cone::new(frame.dims, radius / frame.cell);
        let there: Vec<f32> = cells
            .iter()
            .map(|c| f32::from(u8::from(*c != Cell::Empty)))
            .collect();
        let mut part = cone.sum(&there);
        for (p, t) in part.iter_mut().zip(&there) {
            *p = if *t > 0.0 { 1.0 / *p } else { 0.0 };
        }
        Member { cone, there, part }
    }

    pub fn average(&self, x: &[f32]) -> Vec<f32> {
        let own: Vec<f32> = x.iter().zip(&self.there).map(|(x, t)| x * t).collect();
        let mut out = self.cone.sum(&own);
        for (o, p) in out.iter_mut().zip(&self.part) {
            // Rounding must not carry a density past 1.
            *o = (*o * p).min(1.0);
        }
        out
    }

    /// The transpose of [`Member::average`].
    pub fn back(&self, slope: &[f32]) -> Vec<f32> {
        let own: Vec<f32> = slope.iter().zip(&self.part).map(|(s, p)| s * p).collect();
        let mut out = self.cone.sum(&own);
        for (o, t) in out.iter_mut().zip(&self.there) {
            *o *= t;
        }
        out
    }
}

/// A smooth step from 0 to 1 at `level`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edge {
    pub level: f64,
    pub steepness: f64,
}

impl Edge {
    fn ends(&self) -> (f64, f64) {
        let low = (self.steepness * self.level).tanh();
        (low, low + (self.steepness * (1.0 - self.level)).tanh())
    }

    pub fn sharpen(&self, x: &mut [f32]) {
        let (low, whole) = self.ends();
        for x in x {
            let t = (self.steepness * (f64::from(*x) - self.level)).tanh();
            *x = ((low + t) / whole).clamp(0.0, 1.0) as f32;
        }
    }

    /// Multiplies `slope` by the slope of the step at `x`.
    pub fn slopes(&self, x: &[f32], slope: &mut [f32]) {
        let (_, whole) = self.ends();
        for (x, s) in x.iter().zip(slope) {
            let t = (self.steepness * (f64::from(*x) - self.level)).tanh();
            *s *= (self.steepness * (1.0 - t * t) / whole) as f32;
        }
    }
}
