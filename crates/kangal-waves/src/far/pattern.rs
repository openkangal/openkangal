// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pattern of an antenna: where it sends how much, its strongest
//! direction, gain and beams.

use super::{directions, FarField};
use crate::vector::{dot, square};
use std::f64::consts::{PI, TAU};

/// What is sent into each direction of a grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    /// Polar angles from Z, rad.
    pub theta: Vec<f64>,
    /// Angles about Z from X, rad.
    pub phi: Vec<f64>,
    /// W per steradian, by `theta`, then `phi`.
    pub intensity: Vec<f64>,
    /// W, all of the grid.
    pub power: f64,
    /// The strongest direction: `theta`, `phi`.
    pub peak: [f64; 2],
    /// There, W per steradian.
    pub strongest: f64,
}

/// A beam in one plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    /// Between the directions of half the power, rad; `None` when it does
    /// not fall to that.
    pub width: Option<f64>,
    /// The part of the strongest that goes the opposite way; `None` when that
    /// is behind a mirror.
    pub back: Option<f64>,
}

/// The pattern on a grid with `rows` steps from pole to pole.
pub fn pattern(far: &FarField, rows: usize) -> Pattern {
    let rows = rows.max(6);
    let theta: Vec<f64> = (0..=rows).map(|i| PI * i as f64 / rows as f64).collect();
    let columns = 2 * rows;
    let phi: Vec<f64> = (0..columns)
        .map(|i| TAU * i as f64 / columns as f64)
        .collect();
    let mut out = Pattern {
        intensity: Vec::with_capacity(theta.len() * phi.len()),
        theta,
        phi,
        power: 0.0,
        peak: [0.0; 2],
        strongest: 0.0,
    };
    let step = PI / rows as f64;
    for (i, t) in out.theta.iter().enumerate() {
        // The area of a ring of the ball, exact for an even pattern.
        let from = (t - 0.5 * step).max(0.0);
        let to = (t + 0.5 * step).min(PI);
        let area = (from.cos() - to.cos()) * TAU / columns as f64;
        let mut one = None;
        for p in &out.phi {
            let pole = i == 0 || i == rows;
            let u = match one {
                Some(u) if pole => u,
                _ => far.intensity(directions(*t, *p)[0]),
            };
            one = Some(u);
            // Half of what lies around a direction along a mirror is behind it.
            let ray = directions(*t, *p)[0];
            let halved = far.mirrors.iter().filter(|m| ray[m.axis].abs() < 1e-9);
            out.power += u * area * 0.5f64.powi(halved.count() as i32);
            out.intensity.push(u);
            if u > out.strongest {
                (out.strongest, out.peak) = (u, [*t, *p]);
            }
        }
    }
    // The true top lies between the points.
    let mut reach = step;
    while reach > 1e-3 * step {
        let [t, p] = out.peak;
        let across = reach / t.sin().abs().max(0.05);
        let near = [
            [t - reach, p],
            [t + reach, p],
            [t, p - across],
            [t, p + across],
        ];
        let mut moved = false;
        for at in near.into_iter().filter(|at| (0.0..=PI).contains(&at[0])) {
            let u = far.intensity(directions(at[0], at[1])[0]);
            if u > out.strongest * (1.0 + 1e-12) {
                (out.strongest, out.peak, moved) = (u, at, true);
            }
        }
        if !moved {
            reach *= 0.5;
        }
    }
    out.peak[1] = out.peak[1].rem_euclid(TAU);
    out
}

impl Pattern {
    /// How many times more goes into the strongest direction than from an
    /// antenna that sends `power` evenly everywhere: with what is sent the
    /// directivity, with what goes in at the port the gain.
    pub fn over_even(&self, power: f64) -> f64 {
        4.0 * PI * self.strongest / power
    }
}

/// The intensity in the plane of the polar axis at the angle `phi`, all
/// around: `steps` angles from -180° to 180° against Z, those below 0 on the
/// side of `phi + 180°`.
pub fn cut(far: &FarField, phi: f64, steps: usize) -> Vec<[f64; 2]> {
    (0..=steps)
        .map(|i| {
            let angle = TAU * i as f64 / steps as f64 - PI;
            let side = if angle < 0.0 { phi + PI } else { phi };
            let ray = directions(angle.abs(), side)[0];
            [angle, far.intensity(ray)]
        })
        .collect()
}

impl Beam {
    /// The beam around the strongest direction in the plane of the polar axis
    /// through it.
    pub fn of(far: &FarField, p: &Pattern) -> Beam {
        let [theta, phi] = p.peak;
        let at = |angle: f64| {
            // From the peak on over the poles and back.
            let a = (theta + angle + PI).rem_euclid(TAU) - PI;
            let side = if a < 0.0 { phi + PI } else { phi };
            directions(a.abs(), side)[0]
        };
        let half = |way: f64| {
            let u = |a: f64| far.intensity(at(way * a)) - 0.5 * p.strongest;
            let steps = 360;
            let step = PI / f64::from(steps);
            let last = (1..=steps).find(|i| u(f64::from(*i) * step) < 0.0)?;
            // It ends at a mirror: there is no half power on that side.
            far.is_open(at(way * f64::from(last) * step))
                .then_some(())?;
            let (mut lo, mut hi) = (f64::from(last - 1) * step, f64::from(last) * step);
            for _ in 0..30 {
                let m = 0.5 * (lo + hi);
                if u(m) < 0.0 {
                    hi = m;
                } else {
                    lo = m;
                }
            }
            Some(0.5 * (lo + hi))
        };
        let back = at(PI);
        Beam {
            width: half(1.0).zip(half(-1.0)).map(|(a, b)| a + b),
            back: far
                .is_open(back)
                .then(|| far.intensity(back) / p.strongest.max(f64::MIN_POSITIVE)),
        }
    }
}

impl FarField {
    /// The ratio of the long to the short axis of the ellipse the field runs
    /// on in a direction: 1 round, without end straight.
    pub fn axial_ratio(&self, theta: f64, phi: f64) -> f64 {
        let [ray, a, b] = directions(theta, phi);
        let e = self.at(ray);
        let (p, q) = (dot(a, e), dot(b, e));
        let whole = square(e);
        // |p² + q²| is 0 for a round one and |p|² + |q|² for a straight one.
        let straight = (p * p + q * q).norm();
        let (long, short) = (whole + straight, (whole - straight).max(0.0));
        (long / short).sqrt()
    }
}
