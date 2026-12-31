// SPDX-License-Identifier: AGPL-3.0-or-later
//! Inductances by formula: straight bars, thin wires, round loops, and what
//! two coils can hand over (docs/design/electro.md, "By formula").
//!
//! Bars after C. Hoer, C. Love, Journal of Research of the National Bureau of
//! Standards 69C (1965) 127, equation 14: a current spread evenly over the
//! section, both bars along Z. The value of one bar alone has a meaning only
//! in a sum over a closed way.

use crate::MU_0;
use kangal_field::vec3::V3;
use std::f64::consts::{PI, TAU};

/// Along X, Y and Z, mm.
pub type Bar = V3;

/// The terms cancel; less than this part of the largest is no answer.
const LEAST: f64 = 1e-9;

fn asinh_of(a: f64, b: f64, c: f64) -> f64 {
    match a == 0.0 || (b == 0.0 && c == 0.0) {
        true => 0.0,
        false => a * (a / b.hypot(c)).asinh(),
    }
}

/// `atan(a b / (c r))` without its limits, which its factor takes to 0.
fn angle(a: f64, b: f64, c: f64, r: f64) -> f64 {
    match a * b * c == 0.0 {
        true => 0.0,
        false => (a * b / (c * r)).atan(),
    }
}

fn term(x: f64, y: f64, z: f64) -> f64 {
    let [xx, yy, zz] = [x * x, y * y, z * z];
    let r = (xx + yy + zz).sqrt();
    let side = |a: f64, b: f64| a * b / 4.0 - a * a / 24.0 - b * b / 24.0;
    let root = xx * xx + yy * yy + zz * zz - 3.0 * (xx * yy + yy * zz + zz * xx);
    let turns = zz * angle(x, y, z, r) + yy * angle(x, z, y, r) + xx * angle(y, z, x, r);
    side(yy, zz) * asinh_of(x, y, z)
        + side(xx, zz) * asinh_of(y, z, x)
        + side(xx, yy) * asinh_of(z, x, y)
        + root * r / 60.0
        - x * y * z / 6.0 * turns
}

/// H between two bars along Z, the corner of `two` at `at` from that of
/// `one`. `None` when they are so far apart that nothing is left of the
/// digits: take [`thin_wires`].
pub fn bars(one: Bar, two: Bar, at: V3) -> Option<f64> {
    let ends = |k: usize| {
        let (a, d, e) = (one[k], two[k], at[k]);
        [e - a, e + d - a, e + d, e]
    };
    let [x, y, z] = [0, 1, 2].map(ends);
    // Summed with what each step loses (A. Neumaier 1974).
    let (mut sum, mut lost, mut most) = (0.0f64, 0.0, 0.0f64);
    for (i, x) in x.iter().enumerate() {
        for (j, y) in y.iter().enumerate() {
            for (k, z) in z.iter().enumerate() {
                let sign = if (i + j + k) % 2 == 0 { 1.0 } else { -1.0 };
                let v = sign * term(*x, *y, *z);
                let next = sum + v;
                lost += match sum.abs() >= v.abs() {
                    true => (sum - next) + v,
                    false => (v - next) + sum,
                };
                sum = next;
                most = kangal_field::larger(most, v.abs());
            }
        }
    }
    let whole = sum + lost;
    let sections = one[0] * one[1] * two[0] * two[1];
    (whole.is_finite() && whole.abs() > LEAST * most).then(|| MU_0 / (4.0 * PI * sections) * whole)
}

/// H of a bar with itself.
pub fn bar_alone(bar: Bar) -> Option<f64> {
    bars(bar, bar, [0.0; 3])
}

/// H between two thin wires `long` side by side, `apart` from each other.
pub fn thin_wires(long: f64, apart: f64) -> f64 {
    MU_0 / TAU * (long * (long / apart).asinh() - long.hypot(apart) + apart)
}

/// Parts of a round in the sum over two loops.
const PARTS: usize = 720;

/// H between two thin round loops in planes `apart`, the middle of one
/// `aside` from that of the other.
pub fn loops(one: f64, two: f64, apart: f64, aside: f64) -> f64 {
    let step = TAU / PARTS as f64;
    let round: Vec<(f64, f64)> = (0..PARTS).map(|i| (i as f64 * step).sin_cos()).collect();
    let mut sum = 0.0;
    for (s, c) in &round {
        for (t, d) in &round {
            let (x, y) = (one * c - two * d - aside, one * s - two * t);
            sum += (c * d + s * t) / (x * x + y * y + apart * apart).sqrt();
        }
    }
    MU_0 / (4.0 * PI) * one * two * sum * step * step
}

/// What two coils that swing with a capacitor each can hand over at best.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandedOver {
    /// The part of the power that arrives.
    pub share: f64,
    /// The load that takes it, over the resistance of the second coil.
    pub load: f64,
}

/// `coupling`: `M / √(L1 L2)`; `quality`: `ω L / R` of each coil.
pub fn handed_over(coupling: f64, quality: [f64; 2]) -> HandedOver {
    let u = coupling * coupling * quality[0] * quality[1];
    let load = (1.0 + u).sqrt();
    HandedOver {
        share: u / ((1.0 + load) * (1.0 + load)),
        load,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn near(v: f64, wanted: f64, part: f64) {
        assert!((v - wanted).abs() < part * wanted, "{v} is not {wanted}");
    }

    #[test]
    fn a_bar_alone_and_beside_another() {
        let bar = [10.0, 2.0, 100.0];
        let own = 1e9 * bar_alone(bar).unwrap();
        near(own, 66.909_26, 1e-6);
        let other = 1e9 * bars(bar, bar, [0.0, 7.0, 0.0]).unwrap();
        near(other, 46.142_27, 1e-6);
        near(2.0 * (own - other), 41.533_98, 1e-6);
        // Far apart they are thin wires.
        near(
            bars(bar, bar, [0.0, 80.0, 0.0]).unwrap(),
            thin_wires(100.0, 80.0),
            2e-3,
        );
    }

    #[test]
    fn loops_and_what_coils_hand_over() {
        near(1e9 * loops(100.0, 100.0, 100.0, 0.0), 49.407_85, 1e-6);
        near(1e9 * loops(100.0, 100.0, 100.0, 50.0), 41.995_74, 1e-6);
        let best = handed_over(0.2, [100.0, 100.0]);
        near(best.share, 0.904_875, 1e-6);
        near(best.load, 20.024_984, 1e-6);
    }
}
