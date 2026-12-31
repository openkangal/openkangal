// SPDX-License-Identifier: AGPL-3.0-or-later
//! What even waves do to an upright round pile: a slender one by the drag and the push of the
//! water that passes (Morison), a wide one by the wave it throws back (MacCamy and Fuchs).

use crate::sea::wave_number;
use std::f64::consts::{PI, TAU};

/// An upright round pile in even waves, from the ground to the level. SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pile {
    pub diameter: f64,
    pub deep: f64,
    /// From the trough to the crest.
    pub height: f64,
    pub period: f64,
    pub density: f64,
    /// By the speed of the water and by how fast that changes.
    pub drag: f64,
    pub inertia: f64,
    pub g: f64,
}

/// N and N m about the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pushed {
    /// The most of the drag, at the crest, and of the other, a quarter of a wave off.
    pub drag: [f64; 2],
    pub inertia: [f64; 2],
}

impl Pile {
    pub fn wave_number(&self) -> f64 {
        wave_number(TAU / self.period, self.deep, self.g)
    }

    pub fn pushed(&self) -> Pushed {
        let k = self.wave_number();
        let (d, w) = (self.deep, self.density * self.g);
        let kd = k * d;
        // `2 kd / sinh 2 kd` and the like go to 0 in deep water without a number too large.
        let sinh = (2.0 * kd).sinh();
        let part = 2.0 * kd / sinh;
        let by_drag = w * self.drag * self.diameter * self.height * self.height;
        let drag = by_drag / 8.0 * (1.0 + part) / 2.0;
        // The moment, with the two large ones over `sinh`.
        let coth = 1.0 / (2.0 * kd).tanh();
        let own = d * d / (4.0 * sinh) + d / (4.0 * k) - (coth - 1.0 / sinh) / (8.0 * k * k);
        let drag_moment = by_drag * k / 4.0 * own;
        let round = PI * self.diameter * self.diameter / 4.0;
        let inertia = w * self.inertia * round * self.height / 2.0 * kd.tanh();
        // (cosh - 1) / sinh
        let lever = 1.0 - (0.5 * kd).tanh() / kd;
        Pushed {
            drag: [drag, drag_moment],
            inertia: [inertia, inertia * d * lever],
        }
    }
}

/// The most of `a cos|cos| + b sin`, and after how much of a turn from the crest, rad.
pub fn most(a: f64, b: f64) -> [f64; 2] {
    match b < 2.0 * a {
        true => [a + b * b / (4.0 * a), (b / (2.0 * a)).asin()],
        false => [b, PI / 2.0],
    }
}

/// The Bessel functions `[J0, J1, Y0, Y1]` by their integrals over half a turn, whose sums over
/// even steps are exact to rounding, and for Y over the falling part.
fn bessel(x: f64) -> [f64; 4] {
    const TURN: usize = 4000;
    let mut j = [0.0; 2];
    for i in 0..TURN {
        let t = (i as f64 + 0.5) * PI / TURN as f64;
        j[0] += (x * t.sin()).cos();
        j[1] += (t - x * t.sin()).cos();
    }
    let j = j.map(|v| v / TURN as f64);
    // Series of Y0; Y1 by `J1 Y0 - J0 Y1 = 2 / (π x)`.
    const EULER: f64 = 0.577_215_664_901_532_9;
    let quarter = -0.25 * x * x;
    let (mut term, mut sum, mut more) = (1.0, 0.0, 0.0);
    for n in 1..60 {
        term *= quarter / (n * n) as f64;
        more += 1.0 / n as f64;
        sum -= term * more;
    }
    let y0 = 2.0 / PI * (((0.5 * x).ln() + EULER) * j[0] + sum);
    let y1 = (j[1] * y0 - 2.0 / (PI * x)) / j[0];
    [j[0], j[1], y0, y1]
}

/// What stands for the inertia number of a wide pile; `turn`: the radius times the wave number,
/// up to 2.2, before the first zero of J0. `None` outside.
pub fn wide(turn: f64) -> Option<f64> {
    if !(turn > 0.0 && turn <= 2.2) {
        return None;
    }
    let [j0, j1, y0, y1] = bessel(turn);
    let (j, y) = (j0 - j1 / turn, y0 - y1 / turn);
    Some(4.0 / (PI * turn * turn * j.hypot(y)))
}
