// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fill of a smooth boundary (docs/design/gsd-depth.md §2): a map of the
//! unit disc whose value, first and second derivative towards the middle are
//! given on the circle.
//!
//! Each Fourier mode of the boundary is run inwards by `rⁿ(a + b(1-r²) +
//! c(1-r²)²)`, the solution of the triharmonic equation: smooth everywhere,
//! the middle included. What the modes kept leave over on the circle is added
//! back by terms that vanish towards the middle, so the boundary conditions
//! hold as given and not only up to the last mode.

use super::fill_rim::{step, Rim, Spot};
use super::SurfError;
use crate::gsd_ops::Continuity;
use glam::{DVec2, DVec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Boundary samples and Fourier modes.
const SAMPLES: usize = 512;
const MODES: usize = 32;

/// How much of a side without a support is used to come from the direction
/// its neighbour asks for to its own.
const EASE: f64 = 0.25;

/// A periodic function by its Fourier coefficients (cosine, sine).
struct Series(Vec<(DVec3, DVec3)>);

impl Series {
    fn of(f: &[DVec3]) -> Series {
        let n = f.len();
        Series(
            (0..=MODES)
                .map(|m| {
                    let (mut a, mut b) = (DVec3::ZERO, DVec3::ZERO);
                    for (k, v) in f.iter().enumerate() {
                        let (s, c) = (TAU * ((m * k) % n) as f64 / n as f64).sin_cos();
                        a += *v * c;
                        b += *v * s;
                    }
                    let w = if m == 0 { 1.0 } else { 2.0 } / n as f64;
                    (a * w, b * w)
                })
                .collect(),
        )
    }

    /// The sum of the modes, mode `m` times `by(m)`.
    fn sum(&self, theta: f64, by: impl Fn(f64) -> f64) -> DVec3 {
        let (s1, c1) = theta.sin_cos();
        let (mut s, mut c) = (0.0, 1.0);
        let mut out = DVec3::ZERO;
        for (m, (a, b)) in self.0.iter().enumerate() {
            out += (*a * c + *b * s) * by(m as f64);
            (s, c) = (s * c1 + c * s1, c * c1 - s * s1);
        }
        out
    }
}

/// The boundary's values at an angle: the point, the two derivatives towards
/// the middle asked for, and what the modes make of the three.
#[derive(Clone, Copy)]
struct Edge {
    want: [DVec3; 3],
    have: [DVec3; 3],
}

pub(super) struct Disc<'a> {
    rim: &'a Rim<'a>,
    f: Series,
    b: Series,
    c: Series,
    seen: RefCell<HashMap<u64, Edge>>,
}

impl<'a> Disc<'a> {
    pub fn new(rim: &'a Rim<'a>) -> Result<Disc<'a>, SurfError> {
        let theta = |k: usize| TAU * k as f64 / SAMPLES as f64;
        let length = rim.arc.length();
        let spots: Vec<Spot> = (0..SAMPLES)
            .map(|k| rim.spot(length * k as f64 / SAMPLES as f64))
            .collect();
        let f = Series::of(&spots.iter().map(|s| s.at).collect::<Vec<_>>());
        let zero = || Series(vec![(DVec3::ZERO, DVec3::ZERO); MODES + 1]);
        let mut disc = Disc {
            rim,
            f,
            b: zero(),
            c: zero(),
            seen: RefCell::new(HashMap::new()),
        };
        // b = (n f + g) / 2 from the first derivative g.
        let g: Vec<DVec3> = (0..SAMPLES).map(|k| disc.first(theta(k))).collect();
        if g.iter().any(|v| !v.is_finite()) {
            return Err(SurfError::Degenerate);
        }
        disc.b = Series(
            Series::of(&g)
                .0
                .iter()
                .zip(&disc.f.0)
                .enumerate()
                .map(|(m, (g, f))| {
                    let n = m as f64;
                    (0.5 * (f.0 * n + g.0), 0.5 * (f.1 * n + g.1))
                })
                .collect(),
        );
        // c = what the second derivative h lacks, over 8.
        let lack: Vec<DVec3> = (0..SAMPLES)
            .map(|k| {
                let t = theta(k);
                disc.second(t, disc.first(t)) - disc.second_of_modes(t)
            })
            .collect();
        disc.c = Series(
            Series::of(&lack)
                .0
                .iter()
                .map(|(a, b)| (*a / 8.0, *b / 8.0))
                .collect(),
        );
        Ok(disc)
    }

    fn spot(&self, theta: f64) -> Spot {
        self.rim.spot(self.rim.arc.length() * theta / TAU)
    }

    /// The first derivative towards the middle asked for at `theta`: the one
    /// of the harmonic map, turned to follow the support.
    fn first(&self, theta: f64) -> DVec3 {
        let own = |theta: f64| self.f.sum(theta, |n| -n);
        let spot = self.spot(theta);
        let d = own(theta);
        if self.rim.continuity(spot.curve) != Continuity::Point {
            return self.rim.steered(&spot, d, self.pull(theta, &spot));
        }
        // A side without a support comes from the direction of the side
        // before it and goes to that of the side after.
        self.eased(theta, &spot, d, |at, end| {
            self.rim.steered(end, own(at), self.pull(at, end)) - own(at)
        })
    }

    /// The tension at `theta`.
    fn pull(&self, theta: f64, spot: &Spot) -> f64 {
        let [from, to] = self.ends(spot.curve);
        let s = self.rim.arc.length() * theta.rem_euclid(TAU) / TAU;
        self.rim
            .tension(spot.curve, (s - from) / (to - from).max(1e-300))
    }

    /// The lengths at which curve `k` of the boundary starts and ends.
    fn ends(&self, k: usize) -> [f64; 2] {
        let arc = &self.rim.arc;
        let joints = arc.joints();
        let from = if k == 0 { 0.0 } else { joints[k - 1] };
        [from, joints.get(k).copied().unwrap_or(arc.length())]
    }

    /// The second derivative asked for, when the first is `v`: the modes'
    /// own, its height over the support's tangent plane set to the support's.
    fn second(&self, theta: f64, v: DVec3) -> DVec3 {
        let spot = self.spot(theta);
        let own = self.second_of_modes(theta);
        if self.rim.continuity(spot.curve) != Continuity::Curvature {
            return self.eased(theta, &spot, own, |at, end| {
                self.lift(end, self.first(at), self.second_of_modes(at))
            });
        }
        own + self.lift(&spot, v, own)
    }

    /// What `own` lacks for the curvature of the support at `spot`.
    fn lift(&self, spot: &Spot, v: DVec3, own: DVec3) -> DVec3 {
        if self.rim.continuity(spot.curve) != Continuity::Curvature {
            return DVec3::ZERO;
        }
        self.rim
            .held(spot, v)
            .map_or(DVec3::ZERO, |h| h.n * (h.bend(v) - own.dot(h.n)))
    }

    /// `d` on a side that is free, plus the change `change` its neighbours
    /// make at its two ends, fading out along it.
    fn eased(
        &self,
        theta: f64,
        spot: &Spot,
        d: DVec3,
        change: impl Fn(f64, &Spot) -> DVec3,
    ) -> DVec3 {
        let arc = &self.rim.arc;
        let n = arc.curves.len();
        if n < 2 {
            return d;
        }
        let length = arc.length();
        let s = length * theta.rem_euclid(TAU) / TAU;
        let [from, to] = self.ends(spot.curve);
        let x = (s - from) / (to - from).max(1e-300);
        let mut out = d;
        for (share, curve, at_end, at) in [
            (x, (spot.curve + n - 1) % n, true, from),
            (1.0 - x, (spot.curve + 1) % n, false, to),
        ] {
            if share >= EASE || self.rim.continuity(curve) == Continuity::Point {
                continue;
            }
            let domain = arc.curves[curve].domain();
            let end = self.rim.spot_on(curve, domain[usize::from(at_end)]);
            out += change(TAU * at / length, &end) * (1.0 - step(share / EASE));
        }
        out
    }

    /// The second derivative of the modes on the circle without `c`.
    fn second_of_modes(&self, theta: f64) -> DVec3 {
        self.f.sum(theta, |n| n * (n - 1.0)) - self.b.sum(theta, |n| 4.0 * n + 2.0)
    }

    fn edge(&self, theta: f64) -> Edge {
        if let Some(e) = self.seen.borrow().get(&theta.to_bits()) {
            return *e;
        }
        let first = self.first(theta);
        let e = Edge {
            want: [self.spot(theta).at, first, self.second(theta, first)],
            have: [
                self.f.sum(theta, |_| 1.0),
                self.b.sum(theta, |_| 2.0) - self.f.sum(theta, |n| n),
                self.second_of_modes(theta) + self.c.sum(theta, |_| 8.0),
            ],
        };
        self.seen.borrow_mut().insert(theta.to_bits(), e);
        e
    }

    /// The fill at the radius `r` and the angle `theta`.
    pub fn at(&self, r: f64, theta: f64) -> DVec3 {
        let h = 1.0 - r * r;
        let power = |n: f64| r.powi(n as i32);
        let modes = self.f.sum(theta, power)
            + self.b.sum(theta, |n| h * power(n))
            + self.c.sum(theta, |n| h * h * power(n));
        let q = step(r);
        if q == 0.0 {
            return modes;
        }
        let e = self.edge(theta);
        let d = 1.0 - r;
        modes
            + ((e.want[0] - e.have[0])
                + (e.want[1] - e.have[1]) * d
                + (e.want[2] - e.have[2]) * (0.5 * d * d))
                * q
    }

    pub fn at_point(&self, x: DVec2) -> DVec3 {
        self.at(x.length(), x.y.atan2(x.x))
    }

    /// Zero to the second order on the circle, 1 in the middle.
    pub fn bump(x: DVec2) -> f64 {
        (1.0 - x.length_squared()).max(0.0).powi(3)
    }
}
