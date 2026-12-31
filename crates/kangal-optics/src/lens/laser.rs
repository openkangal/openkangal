// SPDX-License-Identifier: AGPL-3.0-or-later
//! A laser beam through a lens, near its axis (H. Kogelnik, T. Li, Laser Beams
//! and Resonators, 1966). Light of a laser has no focus point but a waist:
//! the smaller it is, the faster the beam grows beside it.

use super::first_order::Near;
use super::System;
use crate::error::OpticsError;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laser {
    pub nm: f64,
    /// The radius of its waist, mm, to where the light has fallen to 1/e² of
    /// the middle.
    pub waist: f64,
    /// How far before the first surface the waist is, mm; negative: behind.
    pub before: f64,
    /// How many times as fast as the best possible beam it grows (M²).
    pub quality: f64,
}

/// What the lens makes of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shone {
    /// The radius of the beam at each surface, mm.
    pub radii: Vec<f64>,
    /// The radius of the waist behind the last surface.
    pub waist: f64,
    /// Where that waist is, in the frame of the lens. Before the last surface
    /// when the beam leaves it already growing.
    pub place: f64,
    /// Half the angle the beam grows by far away, radians.
    pub spread: f64,
    /// How far from the waist the beam is √2 times as wide, mm.
    pub depth: f64,
    /// The part of the light that gets through the narrowest rim, 0 to 1, and
    /// which surface that is.
    pub through: f64,
    pub narrowest: usize,
}

impl Laser {
    pub fn through(&self, system: &System) -> Result<Shone, OpticsError> {
        let sound = |v: f64| v.is_finite() && v > 0.0;
        if !sound(self.waist) || !self.before.is_finite() {
            return Err(OpticsError::Value("the waist of the beam"));
        }
        if !(sound(self.quality) && self.quality >= 1.0) {
            return Err(OpticsError::Value("the quality of the beam"));
        }
        let colour = system.colour(self.nm)?;
        let n = system.signed(&colour);
        // λ·M²/π, mm.
        let grain = self.quality * self.nm * 1e-6 / PI;
        // y over n·slope, as a number with an imaginary part. In air at the
        // first surface: the way from the waist, and its depth.
        let depth = n[0] * self.waist * self.waist / grain;
        let start = [self.before / n[0], depth / n[0]];
        let level = system.near(Near { y: 1.0, w: 0.0 }, &n);
        let slanted = system.near(Near { y: 0.0, w: 1.0 }, &n);
        // (A·q + B)/(C·q + D), its parts and the size of the lower one.
        let at = |i: usize| {
            let (a, c) = (level[i].y, level[i].w);
            let (b, d) = (slanted[i].y, slanted[i].w);
            let up = [a * start[0] + b, a * start[1]];
            let low = [c * start[0] + d, c * start[1]];
            let square = low[0] * low[0] + low[1] * low[1];
            [
                (up[0] * low[0] + up[1] * low[1]) / square,
                (up[1] * low[0] - up[0] * low[1]) / square,
            ]
        };
        let radius = |[re, im]: [f64; 2]| (grain * (re * re + im * im) / im).sqrt();
        let count = system.surfaces.len();
        let radii: Vec<f64> = (0..count).map(|i| radius(at(i))).collect();
        let behind = at(count);
        let last = n[count];
        let waist = (grain * behind[1]).sqrt();
        if !radii.iter().all(|r| r.is_finite()) || !sound(waist) {
            return Err(OpticsError::NoPower);
        }
        let mut least = (1.0, 0);
        for (i, (s, w)) in system.surfaces.iter().zip(&radii).enumerate() {
            let part = 1.0 - (-2.0 * (s.clear / w).powi(2)).exp();
            if part < least.0 {
                least = (part, i);
            }
        }
        Ok(Shone {
            radii,
            waist,
            place: system.surfaces[count - 1].place - behind[0] * last,
            spread: grain / (waist * last.abs()),
            depth: behind[1] * last.abs(),
            through: least.0,
            narrowest: least.1,
        })
    }
}
