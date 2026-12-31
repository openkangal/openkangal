// SPDX-License-Identifier: AGPL-3.0-or-later
//! The whirling that masses off the axis drive, once a turn.

use crate::matrices::Matrices;
use crate::{Rotor, RotorError};
use faer::linalg::solvers::Solve;
use faer::Mat;
use kangal_response::Complex;

/// A mass off the axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unbalance {
    pub station: usize,
    /// Mass times distance.
    pub moment: f64,
    /// Where it stands around the axis, radians from `x` at the time 0.
    pub angle: f64,
}

/// The way of the axis at one station.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// The longest and the shortest distance from the centre.
    pub major: f64,
    /// Below zero when it runs against the turning.
    pub minor: f64,
    /// How far the longest `x` is behind the mark on the shaft, radians.
    pub phase: f64,
    /// Where the centre is, in `x` and `y`, when the mark passes `x`.
    pub at_mark: [f64; 2],
}

/// The rotor under its unbalance at one speed.
#[derive(Clone, Debug, PartialEq)]
pub struct Whirled {
    pub speed: f64,
    /// Per station.
    pub orbits: Vec<Orbit>,
    /// The largest force of every bearing over a turn.
    pub bearing_forces: Vec<f64>,
    /// What is left of the equations over the load.
    pub remainder: f64,
}

/// The largest length of `Re((x, y) exp(i t))` over a turn, the shortest with
/// the sign of its sense.
fn ellipse(x: Complex, y: Complex) -> (f64, f64) {
    // Two circles, one with the turning and one against it.
    let turned = Complex::I * y;
    let with = (x + turned).amplitude() / 2.0;
    let against = (x + turned * -1.0).amplitude() / 2.0;
    (with + against, with - against)
}

impl Rotor {
    /// The response at each of `speeds`, rad/s.
    pub fn unbalance(
        &self,
        speeds: &[f64],
        unbalances: &[Unbalance],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Whirled>, RotorError> {
        for u in unbalances {
            if u.station >= self.stations.len() {
                return Err(RotorError::NoSuchStation(u.station));
            }
            if !(u.moment.is_finite() && u.angle.is_finite()) {
                return Err(RotorError::BadValue("an unbalance"));
            }
        }
        let mut out = Vec::with_capacity(speeds.len());
        for &speed in speeds {
            if stopped() {
                return Err(RotorError::Stopped);
            }
            out.push(self.whirled(speed, unbalances)?);
        }
        Ok(out)
    }

    fn whirled(&self, speed: f64, unbalances: &[Unbalance]) -> Result<Whirled, RotorError> {
        let m = self.matrices(speed)?;
        let n = self.plane();
        let mut force = vec![Complex::ZERO; m.mass.nrows()];
        for u in unbalances {
            let pull = Complex::turned(u.angle) * (u.moment * speed * speed);
            force[2 * u.station] += pull;
            // `y` follows a quarter of a turn later.
            force[n + 2 * u.station] += pull * Complex::new(0.0, -1.0);
        }
        let (x, remainder) = swing(&m, speed, &force)?;
        let orbit = |s: usize| {
            let own = [x[2 * s], x[n + 2 * s]];
            let (major, minor) = ellipse(own[0], own[1]);
            Orbit {
                major,
                minor,
                phase: own[0].phase(),
                at_mark: own.map(|v| v.re),
            }
        };
        let carried = |(k, b): (usize, &crate::Bearing)| {
            let own = b.at(speed);
            let [first, second, ..] = self.seen(k);
            let at = [first, second].map(|row| {
                let mut sum = Complex::ZERO;
                row.iter().for_each(|(i, by)| sum += x[*i] * *by);
                sum
            });
            let along = |i: usize| {
                let mut sum = Complex::ZERO;
                for (j, x) in at.iter().enumerate() {
                    sum += *x * Complex::new(own.stiffness[i][j], speed * own.damping[i][j]);
                }
                sum
            };
            ellipse(along(0), along(1)).0
        };
        Ok(Whirled {
            speed,
            orbits: (0..self.stations.len()).map(orbit).collect(),
            bearing_forces: self.bearings.iter().enumerate().map(carried).collect(),
            remainder,
        })
    }
}

/// Solves `(K - w² M + i w C) x = f` as real equations of twice the size;
/// also what is left of them over the load.
pub(crate) fn swing(
    m: &Matrices,
    w: f64,
    f: &[Complex],
) -> Result<(Vec<Complex>, f64), RotorError> {
    let n = f.len();
    let a = Mat::from_fn(2 * n, 2 * n, |i, j| {
        let at = (i % n, j % n);
        if (i < n) == (j < n) {
            m.stiffness[at] - w * w * m.mass[at]
        } else {
            let side = if i < n { -1.0 } else { 1.0 };
            side * w * m.damping[at]
        }
    });
    let b = Mat::from_fn(2 * n, 1, |i, _| if i < n { f[i].re } else { f[i - n].im });
    let x = a.partial_piv_lu().solve(&b);
    let left = &a * &x - &b;
    let load = b.norm_l2();
    let remainder = if load > 0.0 {
        left.norm_l2() / load
    } else {
        0.0
    };
    if !remainder.is_finite() {
        // Right on a critical speed without damping.
        return Err(RotorError::NoConvergence);
    }
    let at = |i: usize| Complex::new(x[(i, 0)], x[(n + i, 0)]);
    Ok(((0..n).map(at).collect(), remainder))
}
