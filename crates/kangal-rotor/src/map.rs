// SPDX-License-Identifier: AGPL-3.0-or-later
//! The critical speeds over the stiffness of the bearings: the map from
//! which one reads how stiff they have to be (J. M. Vance, Rotordynamics of
//! Turbomachinery, 1988; docs/design/rotor-dynamics.md, "The map").
//!
//! With the same stiffness all round and without damping the shaft runs in
//! circles. One that turns with the shaft, once a turn, bends it to a shape
//! that stands still as seen from the shaft: `K u = w² (M - G) u` in one
//! plane, where `G` holds the inertias about the axis. That is a problem with
//! symmetric matrices, so no critical speed can be missed.

use crate::beam::Beam;
use crate::{Rotor, RotorError};
use faer::{Mat, Side};

/// A stiffness below this part of the largest one holds nothing.
const NOTHING: f64 = 1e-13;

impl Rotor {
    /// The speeds, rising and `count` at most, at which unbalance finds a
    /// motion of the rotor when all its bearings have `stiffness`, the same
    /// all round, and no damping.
    pub fn criticals_on(&self, stiffness: f64, count: usize) -> Result<Vec<f64>, RotorError> {
        self.check()?;
        if self.housing.is_some() {
            return Err(RotorError::BadValue(
                "a housing in the map over the stiffness of the bearings",
            ));
        }
        if !(stiffness > 0.0 && stiffness.is_finite()) {
            return Err(RotorError::BadValue("the stiffness of the bearings"));
        }
        let n = self.plane();
        let mut held = Mat::<f64>::zeros(n, n);
        let mut moved = Mat::<f64>::zeros(n, n);
        for piece in &self.shaft {
            let length = self.stations[piece.gap + 1] - self.stations[piece.gap];
            let beam = Beam::new(piece, length, self.without_shear);
            for i in 0..4 {
                for j in 0..4 {
                    let at = (2 * piece.gap + i, 2 * piece.gap + j);
                    held[at] += beam.stiffness[i][j];
                    moved[at] += beam.mass[i][j] - beam.gyroscopic[i][j];
                }
            }
        }
        for d in &self.discs {
            let at = 2 * d.station;
            moved[(at, at)] += d.mass;
            moved[(at + 1, at + 1)] += d.diametral - d.polar;
        }
        for b in &self.bearings {
            let at = 2 * b.station;
            held[(at, at)] += stiffness;
            held[(at + 1, at + 1)] += b.at(0.0).tilting;
        }
        lowest(&held, &moved, count)
    }

    /// [`Rotor::criticals_on`] for each of `stiffness`: a line over it for
    /// each motion. A disc whose inertia about the axis is the larger one
    /// takes motions away, so there may be fewer lines than `count`.
    pub fn critical_map(
        &self,
        stiffness: &[f64],
        count: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Vec<[f64; 2]>>, RotorError> {
        let mut lines: Vec<Vec<[f64; 2]>> = vec![Vec::new(); count];
        for &k in stiffness {
            if stopped() {
                return Err(RotorError::Stopped);
            }
            let own = self.criticals_on(k, count)?;
            for (line, speed) in lines.iter_mut().zip(own) {
                line.push([k, speed]);
            }
        }
        lines.retain(|l| !l.is_empty());
        Ok(lines)
    }
}

/// The roots `w` of `held u = w² moved u`, the lowest first. `held` must hold
/// everything; `moved` need not be above zero.
fn lowest(held: &Mat<f64>, moved: &Mat<f64>, count: usize) -> Result<Vec<f64>, RotorError> {
    let n = held.nrows();
    let bad = |_| RotorError::NoConvergence;
    let scale: Vec<f64> = (0..n).map(|i| held[(i, i)].sqrt().recip()).collect();
    if !scale.iter().all(|s| s.is_finite()) {
        return Err(RotorError::NotHeld);
    }
    let even = Mat::from_fn(n, n, |i, j| scale[i] * held[(i, j)] * scale[j]);
    let own = even.self_adjoint_eigen(Side::Lower).map_err(bad)?;
    if !(own.S()[0] > NOTHING * own.S()[n - 1]) {
        return Err(RotorError::NotHeld);
    }
    let root = Mat::from_fn(n, n, |i, j| scale[i] * own.U()[(i, j)] / own.S()[j].sqrt());
    let reduced = root.transpose() * moved * &root;
    let eigen = reduced.self_adjoint_eigen(Side::Lower).map_err(bad)?;
    // `1 / w²`, the largest one first; what is not above zero has no speed.
    let theta = (0..n).map(|k| eigen.S()[n - 1 - k]);
    let real = theta.take_while(|t| *t > 0.0);
    Ok(real.take(count).map(|t| t.sqrt().recip()).collect())
}
