// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motors by a few numbers of them.

use crate::part::{Domain, Now, Part, Store};
use crate::BlockError;
use std::f64::consts::TAU;

const SHAFT: [Domain; 1] = [Domain::Turning];

fn all_above_0(all: &[f64]) -> bool {
    all.iter().all(|v| *v > 0.0 && v.is_finite())
}

/// A motor with brushes. Input: the voltage. Gives the current, the torque
/// and the heat in its winding.
pub struct BrushMotor {
    resistance: f64,
    inductance: f64,
    /// N m/A and V s.
    constant: f64,
    inertia: f64,
}

impl BrushMotor {
    pub fn new(
        resistance: f64,
        inductance: f64,
        constant: f64,
        inertia: f64,
    ) -> Result<BrushMotor, BlockError> {
        match all_above_0(&[resistance, inductance, constant, inertia]) {
            true => Ok(BrushMotor {
                resistance,
                inductance,
                constant,
                inertia,
            }),
            false => BlockError::drawn("the numbers of a motor are above 0"),
        }
    }
}

impl Part for BrushMotor {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        3
    }

    fn joints(&self) -> &[Domain] {
        &SHAFT
    }

    fn states(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let i = now.states[0];
        out.copy_from_slice(&[i, self.constant * i, self.resistance * i * i]);
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        let back = self.constant * now.speeds[0];
        out[0] = (now.inputs[0] - self.resistance * now.states[0] - back) / self.inductance;
    }

    fn store(&self, _joint: usize) -> Option<Store> {
        Some(Store {
            size: self.inertia,
            start: 0.0,
        })
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.constant * now.states[0];
    }
}

/// An induction motor on three phases, in axes that turn with the voltage, so
/// that all stands still when it has settled. Inputs: the voltage between two
/// lines, V effective, and its frequency, Hz. Gives the largest value of the
/// current of a phase, the torque and the heat in its windings.
pub struct InductionMotor {
    pairs: f64,
    /// Of a phase of the stator, and of the rotor seen from there, ohm.
    resistance: [f64; 2],
    /// Linkage of each with its own current, H, and of both together.
    own: [f64; 2],
    both: f64,
    inertia: f64,
}

impl InductionMotor {
    /// `leaks` and `both` in H.
    pub fn new(
        pairs: u32,
        resistance: [f64; 2],
        leaks: [f64; 2],
        both: f64,
        inertia: f64,
    ) -> Result<InductionMotor, BlockError> {
        let is_good = pairs > 0
            && all_above_0(&resistance)
            && all_above_0(&leaks)
            && all_above_0(&[both, inertia]);
        match is_good {
            true => Ok(InductionMotor {
                pairs: f64::from(pairs),
                resistance,
                own: leaks.map(|l| l + both),
                both,
                inertia,
            }),
            false => BlockError::drawn("the numbers of a motor are above 0"),
        }
    }

    /// Currents of stator and rotor along one axis from both linkages.
    fn currents(&self, stator: f64, rotor: f64) -> [f64; 2] {
        let [s, r] = self.own;
        let m = self.both;
        let det = s * r - m * m;
        [
            (r * stator - m * rotor) / det,
            (s * rotor - m * stator) / det,
        ]
    }

    fn torque(&self, x: &[f64]) -> f64 {
        let ([d, _], [q, _]) = (self.currents(x[0], x[2]), self.currents(x[1], x[3]));
        1.5 * self.pairs * (x[0] * q - x[1] * d)
    }
}

impl Part for InductionMotor {
    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        3
    }

    fn joints(&self) -> &[Domain] {
        &SHAFT
    }

    /// Linkages: stator along both axes, rotor along both.
    fn states(&self) -> Vec<f64> {
        vec![0.0; 4]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let x = now.states;
        let ([d, dr], [q, qr]) = (self.currents(x[0], x[2]), self.currents(x[1], x[3]));
        let [r1, r2] = self.resistance;
        let heat = 1.5 * (r1 * (d * d + q * q) + r2 * (dr * dr + qr * qr));
        out.copy_from_slice(&[d.hypot(q), self.torque(x), heat]);
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        let x = now.states;
        let voltage = now.inputs[0] * (2.0f64 / 3.0).sqrt();
        let turns = TAU * now.inputs[1];
        let slips = turns - self.pairs * now.speeds[0];
        let ([d, dr], [q, qr]) = (self.currents(x[0], x[2]), self.currents(x[1], x[3]));
        let [r1, r2] = self.resistance;
        out[0] = turns * x[1] - r1 * d;
        out[1] = voltage - turns * x[0] - r1 * q;
        out[2] = slips * x[3] - r2 * dr;
        out[3] = -slips * x[2] - r2 * qr;
    }

    fn store(&self, _joint: usize) -> Option<Store> {
        Some(Store {
            size: self.inertia,
            start: 0.0,
        })
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.torque(now.states);
    }
}
