// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large a step may be while something melts. Where a node reaches the
//! melting range, or has taken up all its latent heat, its temperature
//! stops or starts at once, and a step across that moment has an error in
//! proportion to its size. The heat still to come says when that will be, so
//! a step ends before it or is short enough to cross it.
//! Design: `docs/design/heat.md`, "Over time".

use crate::system::System;

/// The largest bend the estimate of a step can find, as a part of the change
/// of speed on its way: where the change comes at once or between the two
/// stages, 2 / (1 - 1/√2).
const SHARPEST: f64 = 6.83;
/// How much a step is shortened until it fits.
const SHORTER: f64 = 0.8;
/// The least part of the sharpest bend that is reckoned with.
const LEAST: f64 = 0.05;

/// Which steps fit, learned from those made.
pub(crate) struct Fronts {
    /// Does any capacity change with temperature?
    any: bool,
    /// The heat (mW) each freedom took up at the end of the last step.
    taken: Option<Vec<f64>>,
    /// The bend met so far, as a part of the sharpest.
    part: f64,
    /// The change of speed expected in the step that is tried, K/s.
    expected: f64,
}

impl Fronts {
    pub fn new(system: &System) -> Fronts {
        let varies = |b: &crate::HeatBody| {
            let capacity = b.material.capacity.as_ref();
            capacity.is_some_and(|c| !c.is_constant())
        };
        Fronts {
            any: system.model.bodies.iter().any(varies),
            taken: None,
            part: 1.0,
            expected: 0.0,
        }
    }

    /// The step from the temperatures `t`: at most `size`, at least `least`,
    /// and so that the error it makes on the way over a front, `error` times
    /// its size and the bend, stays below `accuracy`.
    pub fn fit(
        &mut self,
        system: &System,
        t: &[f64],
        mut size: f64,
        least: f64,
        accuracy: f64,
        error: f64,
    ) -> f64 {
        self.expected = 0.0;
        let Some(taken) = &self.taken else {
            return size;
        };
        loop {
            let turn = turn(system, t, taken, size);
            let off = error * SHARPEST * self.part * size * turn;
            if off <= accuracy || size <= least {
                self.expected = turn;
                return size;
            }
            size = (SHORTER * size).max(least);
        }
    }

    /// A step of `size` had this estimated `error`, `factor` as in
    /// [`Fronts::fit`].
    pub fn learn(&mut self, size: f64, error: f64, factor: f64) {
        let sharpest = factor * SHARPEST * size * self.expected;
        if sharpest > 0.0 {
            let met = error / sharpest;
            // Quick to grow careful, slow to grow bold.
            self.part = met.max(0.8 * self.part + 0.2 * met).clamp(LEAST, 1.0);
        }
    }

    /// After a step that was taken.
    pub fn follow(&mut self, taken: &[f64]) {
        if self.any {
            self.taken = Some(taken.to_vec());
        }
    }

    /// After a sudden change nothing is known.
    pub fn forget(&mut self) {
        self.taken = None;
    }
}

/// The largest change of speed (K/s) of a node within `size` from the
/// temperatures `t`, if each goes on to take up the heat `taken`.
fn turn(system: &System, t: &[f64], taken: &[f64], size: f64) -> f64 {
    let mut most = 0.0f64;
    for (b, body) in system.model.bodies.iter().enumerate() {
        let curve = body.material.capacity.as_ref();
        let Some(curve) = curve.filter(|c| !c.is_constant()) else {
            continue;
        };
        for i in system.offsets[b]..system.offsets[b + 1] {
            let volume = system.lumps[i];
            if system.holds[i].is_some() || taken[i] == 0.0 || volume <= 0.0 {
                continue;
            }
            let power = taken[i] / volume;
            let then = curve.after(t[i], size * power);
            let speed = |t: f64| power / curve.at(t);
            most = kangal_field::larger(most, (speed(then) - speed(t[i])).abs());
        }
    }
    most
}
