// SPDX-License-Identifier: AGPL-3.0-or-later
//! What melts under a beam or arc that moves steadily over a thick plate
//! (docs/design/melting-and-sintering.md, "Melt pool"): heat conduction alone,
//! with values that do not change (Rosenthal 1946 for a point, Eagar and Tsai
//! 1983 for a spot).

use glam::DVec3;
use std::f64::consts::PI;

/// The source moves along +x; places are seen from it, z downwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    /// The heat that stays in the plate, W.
    pub power: f64,
    /// mm/s
    pub speed: f64,
    /// W/(mm·K)
    pub conducts: f64,
    /// J/(mm³·K)
    pub holds: f64,
    /// How much warmer than the plate it melts, K.
    pub melts: f64,
    /// The standard deviation of the spot, mm; 0: a point.
    pub spot: f64,
}

/// A place on the edge of the pool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// Behind the source it is below zero, mm.
    pub x: f64,
    /// mm
    pub half_width: f64,
    pub depth: f64,
    /// Where it sets there at its lowest place: K/mm, and how fast the edge
    /// goes square to itself, mm/s.
    pub gradient: f64,
    pub sets: f64,
}

/// What melts.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// mm
    pub width: f64,
    pub depth: f64,
    /// How far it reaches ahead of the source and behind it, mm.
    pub ahead: f64,
    pub behind: f64,
    /// At its last place behind the source: K/mm and K/s.
    pub gradient: f64,
    pub cooling: f64,
    /// From the back to the front.
    pub edge: Vec<Edge>,
}

/// Tracks side by side and layers one on the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracks {
    /// From track to track, mm.
    pub apart: f64,
    /// The height of a layer, mm.
    pub layer: f64,
}

/// Places along the pool.
const PLACES: usize = 48;
/// A step of the integral over time, by the logarithm of the time.
const STEP: f64 = 0.05;
const HALVINGS: usize = 60;

impl Pool {
    pub fn is_sound(&self) -> bool {
        let all = [
            self.power,
            self.speed,
            self.conducts,
            self.holds,
            self.melts,
        ];
        all.iter().all(|v| *v > 0.0 && v.is_finite()) && self.spot >= 0.0 && self.spot.is_finite()
    }

    /// mm²/s
    pub fn spreads(&self) -> f64 {
        self.conducts / self.holds
    }

    /// How far a pool reaches behind a point source, mm; it does not hang on
    /// the speed.
    pub fn tail(&self) -> f64 {
        self.power / (2.0 * PI * self.conducts * self.melts)
    }

    /// How much warmer than the plate it is at `at`, K.
    pub fn above(&self, at: DVec3) -> f64 {
        let (a, v) = (self.spreads(), self.speed);
        if self.spot <= 0.0 {
            let far = at.length();
            let whole = self.power / (2.0 * PI * self.conducts * far);
            return whole * (-v * (at.x + far) / (2.0 * a)).exp();
        }
        let twice = 2.0 * self.spot * self.spot;
        // Heat given off the time `t` ago, for all times.
        let part = |t: f64| {
            let behind = at.x + v * t;
            let flat = (behind * behind + at.y * at.y) / (4.0 * a * t + twice);
            let deep = at.z * at.z / (4.0 * a * t);
            t.sqrt() / (2.0 * a * t + 0.5 * twice) * (-flat - deep).exp()
        };
        let least = (1e-12 * self.spot * self.spot / a).ln();
        let most = (400.0 * a / (v * v) + 40.0 * (at.x.abs() + self.spot) / v).ln();
        let steps = ((most - least) / STEP).ceil().max(1.0) as usize;
        let step = (most - least) / steps as f64;
        let ends = 0.5 * (part(least.exp()) + part(most.exp()));
        let inner = (1..steps).map(|i| part((least + step * i as f64).exp()));
        let sum = ends + inner.sum::<f64>();
        self.power / (PI * self.holds * (4.0 * PI * a).sqrt()) * sum * step
    }

    /// From a place that is molten along `way`: how far it stays so, mm.
    fn reach(&self, from: DVec3, way: DVec3) -> f64 {
        let is_molten = |far: f64| self.above(from + way * far) > self.melts;
        let mut hi = 0.1 * self.tail() + self.spot;
        for _ in 0..HALVINGS {
            if !is_molten(hi) {
                break;
            }
            hi *= 2.0;
        }
        let mut lo = 0.0;
        for _ in 0..HALVINGS {
            let mid = 0.5 * (lo + hi);
            match is_molten(mid) {
                true => lo = mid,
                false => hi = mid,
            }
        }
        0.5 * (lo + hi)
    }

    /// Where on the track it is warmest, mm.
    fn warmest(&self) -> f64 {
        if self.spot <= 0.0 {
            return 0.0;
        }
        let at = |x: f64| self.above(DVec3::new(x, 0.0, 0.0));
        // The heat follows the spot by a few of its sizes at most.
        let [mut lo, mut hi] = [-4.0 * self.spot, self.spot];
        for _ in 0..HALVINGS {
            let third = (hi - lo) / 3.0;
            match at(lo + third) < at(hi - third) {
                true => lo += third,
                false => hi -= third,
            }
        }
        0.5 * (lo + hi)
    }

    /// The slope of the temperature at `at`, K/mm.
    fn slope(&self, at: DVec3) -> DVec3 {
        let small = 1e-4 * self.tail();
        let along = |way: DVec3| {
            let [a, b] = [at + way * small, at - way * small].map(|p| self.above(p));
            (a - b) / (2.0 * small)
        };
        DVec3::new(along(DVec3::X), along(DVec3::Y), along(DVec3::Z))
    }

    fn edge(&self, x: f64) -> Edge {
        let middle = DVec3::new(x, 0.0, 0.0);
        // A point source is without limit in its middle: a hair beside it.
        let hair = 1e-9 * self.tail();
        let half_width = self.reach(middle + DVec3::Y * hair, DVec3::Y) + hair;
        let depth = self.reach(middle + DVec3::Z * hair, DVec3::Z) + hair;
        let slope = self.slope(DVec3::new(x, 0.0, depth));
        let gradient = slope.length();
        Edge {
            x,
            half_width,
            depth,
            gradient,
            sets: self.speed * slope.x.max(0.0) / gradient,
        }
    }

    /// The largest of `size` between the places next to `at`.
    fn largest(&self, edge: &[Edge], size: fn(&Edge) -> f64) -> f64 {
        let place = (0..edge.len()).max_by(|a, b| size(&edge[*a]).total_cmp(&size(&edge[*b])));
        let Some(k) = place else {
            return 0.0;
        };
        let mut lo = edge[k.saturating_sub(1)].x;
        let mut hi = edge[(k + 1).min(edge.len() - 1)].x;
        for _ in 0..24 {
            let third = (hi - lo) / 3.0;
            let [a, b] = [lo + third, hi - third].map(|x| size(&self.edge(x)));
            match a < b {
                true => lo += third,
                false => hi -= third,
            }
        }
        size(&edge[k]).max(size(&self.edge(0.5 * (lo + hi))))
    }

    /// What melts; `None`: nothing does.
    pub fn shape(&self) -> Option<Shape> {
        if !self.is_sound() {
            return None;
        }
        let warmest = self.warmest();
        let middle = DVec3::new(warmest, 0.0, 0.0);
        if self.above(middle) <= self.melts {
            return None;
        }
        let back = warmest - self.reach(middle, -DVec3::X);
        let front = warmest + self.reach(middle, DVec3::X);
        // Closer together at both ends, where it is round.
        let place = |k: usize| {
            let turn = PI * (k as f64 + 0.5) / PLACES as f64;
            0.5 * (back + front) - 0.5 * (front - back) * turn.cos()
        };
        let edge: Vec<Edge> = (0..PLACES).map(|k| self.edge(place(k))).collect();
        let last = self.slope(DVec3::new(back, 0.0, 0.0)).x;
        Some(Shape {
            width: 2.0 * self.largest(&edge, |e| e.half_width),
            depth: self.largest(&edge, |e| e.depth),
            ahead: front,
            behind: -back,
            gradient: last,
            cooling: last * self.speed,
            edge,
        })
    }
}

impl Shape {
    /// How well tracks melt into each other: up to 1 nothing is left between
    /// them. Each is taken as half an ellipse.
    pub fn filled(&self, t: &Tracks) -> f64 {
        (t.apart / self.width).powi(2) + (t.layer / self.depth).powi(2)
    }

    /// How deep two tracks meet, mm; 0: they do not.
    pub fn meets(&self, t: &Tracks) -> f64 {
        self.depth * (1.0 - (t.apart / self.width).powi(2)).max(0.0).sqrt()
    }

    /// The largest distance of tracks that leaves nothing between them, mm; 0:
    /// the layer is too high for any.
    pub fn apart_at_most(&self, layer: f64) -> f64 {
        self.width * (1.0 - (layer / self.depth).powi(2)).max(0.0).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round numbers.
    fn pool(spot: f64) -> Pool {
        Pool {
            power: 100.0,
            speed: 800.0,
            conducts: 0.025,
            holds: 0.0055,
            melts: 1400.0,
            spot,
        }
    }

    fn near(got: f64, want: f64, part: f64) {
        assert!((got / want - 1.0).abs() < part, "{got} for {want}");
    }

    #[test]
    fn a_small_spot_is_a_point() {
        let at = DVec3::new(-0.1, 0.03, 0.02);
        for (spot, want) in [
            (0.0, 3439.6346),
            (0.001, 3439.4716),
            (0.025, 3238.3274),
            (0.05, 2490.3708),
        ] {
            near(pool(spot).above(at), want, 1e-6);
        }
    }

    #[test]
    fn the_pool_of_a_point_is_known() {
        let own = pool(0.0).shape().unwrap();
        near(own.behind, 0.454_728, 1e-5);
        near(own.width, 0.121_338, 1e-4);
        near(own.depth, 0.060_669, 1e-4);
        near(own.gradient, 3078.76, 1e-4);
        near(own.cooling, 2.463_009e6, 1e-4);
        let tracks = |apart| Tracks { apart, layer: 0.03 };
        near(own.filled(&tracks(0.1)), 0.9237, 1e-3);
        near(own.meets(&tracks(0.1)), 0.034_36, 1e-3);
        near(own.filled(&tracks(0.14)), 1.5758, 1e-3);
        assert_eq!(own.meets(&tracks(0.14)), 0.0);
        let most = own.apart_at_most(0.03);
        near(own.filled(&tracks(most)), 1.0, 1e-9);
        assert_eq!(own.apart_at_most(0.1), 0.0);
    }

    #[test]
    fn a_spot_makes_a_wider_and_flatter_pool() {
        let own = pool(0.025).shape().unwrap();
        near(own.width, 0.1336, 0.01);
        near(own.depth, 0.0557, 0.01);
        near(own.behind, 0.428_814, 1e-4);
        assert!(own.edge.windows(2).all(|w| w[0].x < w[1].x));
        assert!(pool(1.0).shape().is_none(), "too wide to melt");
    }
}
