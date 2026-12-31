// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a tool gets to: an end mill stands on a spot, its axis along `d`
//! towards the spindle, and nothing may be in the way of its cutting part, its
//! neck and its holder.

use crate::part::{Part, Spot};
use crate::shop::Cutter;
use glam::DVec3;

/// The rim of the tool is looked at in so many places.
const RIM: usize = 8;
/// That of its neck and holder in so many, and a ring at half their radius too:
/// a thin rib would slip between fewer.
const WIDE_RIM: usize = 24;
/// A tool that touches a wall on both sides still passes.
const EASE: f64 = 0.97;
/// A wall along the tool's axis may lean over it by this much (sine).
pub const ALONG: f64 = 5e-3;
/// A face with its normal this near to `d` (cosine) is a floor.
pub const FLOOR: f64 = 0.9999;

/// The frame of a tool: its axis, the points of its rim, and those of the
/// wider steps above, from where each of them begins.
pub struct Tool {
    pub d: DVec3,
    rim: [DVec3; RIM],
    above: Vec<DVec3>,
}

impl Tool {
    pub fn new(d: DVec3, cutter: &Cutter) -> Tool {
        let (x, y) = d.any_orthonormal_pair();
        let on_rim = |k: usize, count: usize, radius: f64| {
            // Turned a little: seams of round faces lie along the axes.
            let (s, c) = (std::f64::consts::TAU * (k as f64 + 0.17) / count as f64).sin_cos();
            (x * c + y * s) * radius
        };
        // Whatever is no wider than what is below it passes where that does.
        let mut widest = cutter.radius();
        let mut above = Vec::new();
        for [from, radius] in cutter.stations().skip(1) {
            if radius > widest {
                let inner = Some(0.5 * radius).filter(|r| *r > widest);
                for r in std::iter::once(radius).chain(inner) {
                    above.extend((0..WIDE_RIM).map(|k| on_rim(k, WIDE_RIM, r) + d * from));
                }
                widest = radius;
            }
        }
        Tool {
            d,
            rim: std::array::from_fn(|k| on_rim(k, RIM, cutter.radius())),
            above,
        }
    }

    fn radius(&self) -> f64 {
        self.rim[0].length()
    }

    /// Is the room of the tool above its end at `at` free?
    fn free(&self, part: &Part, at: DVec3) -> bool {
        let points = std::iter::once(DVec3::ZERO).chain(self.rim.iter().map(|r| *r * EASE));
        let mut above = self.above.iter();
        points.into_iter().all(|r| part.open(at + r, self.d))
            && above.all(|r| part.open(at + *r, self.d))
    }

    /// Does the tool get to `s`: with its flat end on it, with its side or
    /// the edge of its end against it, or with a round end?
    pub fn reaches(&self, part: &Part, s: &Spot) -> bool {
        self.stands(part, s, &mut |at| self.free(part, at))
    }

    /// Tries the places the end of the tool can be at to get to `s`, until one is
    /// `free`.
    fn stands(&self, part: &Part, s: &Spot, free: &mut dyn FnMut(DVec3) -> bool) -> bool {
        let up = s.n.dot(self.d);
        if up < -ALONG {
            return false;
        }
        let at = s.p + (s.n + self.d) * part.off();
        if !part.open(at, self.d) {
            return false;
        }
        let r = self.radius();
        if r <= 0.0 {
            return true;
        }
        let side = s.n - self.d * up;
        if up > FLOOR {
            // Anywhere on the floor, as long as the end covers the spot.
            return free(at) || self.rim.iter().any(|c| free(at + *c * EASE));
        }
        free(at + side.normalize_or_zero() * r) || free(at + s.n * r)
    }

    /// How far this tool, which has no neck and no holder of its own, must stand
    /// out of a holder of the radius `holder` to get to `s`; `None`: it does
    /// not get there however long it is.
    pub fn stands_out(&self, part: &Part, s: &Spot, holder: f64) -> Option<f64> {
        let (x, y) = self.d.any_orthonormal_pair();
        let high = 2.0 * part.size();
        let under = |k: usize| {
            let radius = if k < WIDE_RIM { holder } else { 0.5 * holder };
            let turn = std::f64::consts::TAU * (k as f64 + 0.17) / WIDE_RIM as f64;
            (x * turn.cos() + y * turn.sin()) * radius
        };
        // What stands highest under the holder.
        let highest = |at: DVec3| {
            let top = |k| part.hit(at + under(k) + self.d * high, -self.d);
            let tops = (0..2 * WIDE_RIM).filter_map(top).map(|(far, _)| high - far);
            tops.fold(0.0, f64::max)
        };
        let mut least: Option<f64> = None;
        self.stands(part, s, &mut |at| {
            if self.free(part, at) {
                let own = highest(at);
                least = Some(least.map_or(own, |l| l.min(own)));
            }
            false
        });
        least
    }
}
