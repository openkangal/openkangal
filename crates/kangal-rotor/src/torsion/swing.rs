// SPDX-License-Identifier: AGPL-3.0-or-later
//! The swing of torque in a shaft line that torques drive so many times a
//! turn.

use super::ShaftLine;
use crate::RotorError;
use faer::linalg::solvers::Solve;
use faer::Mat;
use kangal_response::Complex;

/// A torque that swings about its mean while the line runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingingTorque {
    /// The disc it acts on.
    pub disc: usize,
    /// How far it goes to each side of its mean.
    pub size: f64,
    /// How often it comes while the shaft of ratio 1 turns once.
    pub order: f64,
    /// Behind the others of the same order, radians.
    pub angle: f64,
}

/// The line at one speed.
#[derive(Clone, Debug, PartialEq)]
pub struct Twisted {
    /// Of the shaft of ratio 1, rad/s.
    pub speed: f64,
    /// How far the torque in each link swings to each side of its mean, on
    /// its own shaft. The parts of different orders are added up: no moment
    /// is worse.
    pub torques: Vec<f64>,
    /// How far each disc swings about its even turning, radians.
    pub angles: Vec<f64>,
    /// What is left of the equations over the load.
    pub remainder: f64,
}

impl ShaftLine {
    /// The steady swinging at `speed`, above zero.
    pub fn twisted(&self, speed: f64, torques: &[SwingingTorque]) -> Result<Twisted, RotorError> {
        if !(speed > 0.0 && speed.is_finite()) {
            return Err(RotorError::BadValue("the speed"));
        }
        let matrices = self.matrices()?;
        for t in torques {
            if t.disc >= self.discs.len() {
                return Err(RotorError::NoSuchStation(t.disc));
            }
            let sound = t.size.is_finite() && t.angle.is_finite();
            if !(sound && t.order > 0.0 && t.order.is_finite()) {
                return Err(RotorError::BadValue("a swinging torque"));
            }
        }
        let mut orders: Vec<f64> = torques.iter().map(|t| t.order).collect();
        orders.sort_unstable_by(f64::total_cmp);
        orders.dedup();
        let mut out = Twisted {
            speed,
            torques: vec![0.0; self.links.len()],
            angles: vec![0.0; self.discs.len()],
            remainder: 0.0,
        };
        for order in orders {
            let mut force = vec![Complex::ZERO; self.discs.len()];
            for t in torques.iter().filter(|t| t.order == order) {
                let ratio = self.discs[t.disc].ratio;
                force[t.disc] += Complex::turned(-t.angle) * (t.size * ratio);
            }
            let w = order * speed;
            let (angles, remainder) = steady(&matrices, w, &force)?;
            out.remainder = kangal_field::larger(out.remainder, remainder);
            for (sum, (a, d)) in out.angles.iter_mut().zip(angles.iter().zip(&self.discs)) {
                *sum += a.amplitude() * d.ratio;
            }
            for (sum, l) in out.torques.iter_mut().zip(&self.links) {
                let [a, b] = l.ends.map(|e| angles[e]);
                let felt = (b - a) * l.ratio * Complex::new(l.stiffness, w * l.damping);
                *sum += felt.amplitude();
            }
        }
        Ok(out)
    }
}

/// Solves `(K - w² J + i w C) x = f` as real equations of twice the size;
/// also what is left of them over the load.
fn steady(
    [inertia, damping, stiffness]: &[Mat<f64>; 3],
    w: f64,
    f: &[Complex],
) -> Result<(Vec<Complex>, f64), RotorError> {
    let n = f.len();
    let a = Mat::from_fn(2 * n, 2 * n, |i, j| {
        let at = (i % n, j % n);
        if (i < n) == (j < n) {
            stiffness[at] - w * w * inertia[at]
        } else {
            let side = if i < n { -1.0 } else { 1.0 };
            side * w * damping[at]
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
        // Right on a natural frequency without damping.
        return Err(RotorError::NoConvergence);
    }
    let at = |i: usize| Complex::new(x[(i, 0)], x[(n + i, 0)]);
    Ok(((0..n).map(at).collect(), remainder))
}
