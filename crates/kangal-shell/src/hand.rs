// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plain formulas for thin parts, for "Compare with Hand Calculation".

use std::f64::consts::PI;

/// `E t³ / (12 (1 - nu²))`.
pub fn plate_stiffness(young: f64, poisson: f64, thickness: f64) -> f64 {
    young * thickness.powi(3) / (12.0 * (1.0 - poisson * poisson))
}

/// The sag in the middle of a thin rectangular plate `a × b`, held but free to
/// turn at its edges, under an even pressure (Navier's series).
pub fn plate_sag(a: f64, b: f64, stiffness: f64, pressure: f64) -> f64 {
    let mut sum = 0.0;
    for m in (1..200).step_by(2) {
        for n in (1..200).step_by(2) {
            let sign = if (m + n) / 2 % 2 == 1 { 1.0 } else { -1.0 };
            let (m, n) = (f64::from(m), f64::from(n));
            sum += sign / (m * n * ((m / a).powi(2) + (n / b).powi(2)).powi(2));
        }
    }
    16.0 * pressure / (PI.powi(6) * stiffness) * sum
}

/// The sag in the middle of a thin round plate held stiffly at its rim.
pub fn round_plate_sag(radius: f64, stiffness: f64, pressure: f64) -> f64 {
    pressure * radius.powi(4) / (64.0 * stiffness)
}

/// The frequency of a thin rectangular plate held but free to turn at its
/// edges, with `m` and `n` half waves; `mass`: per area.
pub fn plate_frequency(sides: [f64; 2], waves: [u32; 2], stiffness: f64, mass: f64) -> f64 {
    let k: f64 = (0..2)
        .map(|i| (f64::from(waves[i]) / sides[i]).powi(2))
        .sum();
    0.5 * PI * k * (stiffness / mass).sqrt()
}

/// The force per length on the sides `b` of a long thin plate held but free to
/// turn at its edges at which it buckles: `4 π² D / b²`.
pub fn plate_buckling(b: f64, stiffness: f64) -> f64 {
    4.0 * PI * PI * stiffness / (b * b)
}

/// The force at which a straight column buckles; `free`: its length over that
/// of a column that can turn at both ends (2 when one end is free).
pub fn column_buckling(young: f64, second_moment: f64, length: f64, free: f64) -> f64 {
    young * second_moment * (PI / (free * length)).powi(2)
}

/// The even moment about its strong axis at which a beam of a section with two
/// axes of symmetry gives way sideways, its ends held upright and free to turn and
/// to warp. `weak`, `twist`, `warping`: `E I` about the weak axis, `G J`, `E Iw`.
pub fn sideways_buckling(weak: f64, twist: f64, warping: f64, length: f64) -> f64 {
    let k = PI / length;
    k * (weak * (twist + warping * k * k)).sqrt()
}

/// The stress along a thin cylinder at which it buckles, without the faults of
/// a real one, which make it a third of this or less.
pub fn cylinder_buckling(young: f64, poisson: f64, radius: f64, thickness: f64) -> f64 {
    young * thickness / (radius * (3.0 * (1.0 - poisson * poisson)).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_plate_has_its_table_value() {
        // 0.00406 q a⁴ / D.
        assert!((plate_sag(1.0, 1.0, 1.0, 1.0) - 0.004_062).abs() < 1e-6);
    }
}
