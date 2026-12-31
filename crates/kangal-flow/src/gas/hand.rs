// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas for a gas along one line, to check a computed flow by hand. `k` is the
//! ratio of the heat capacities, `m` the velocity over that of sound (NACA Report
//! 1135, 1953).

use std::f64::consts::{FRAC_PI_2, PI};

/// Total over static temperature.
pub fn rest_temperature(k: f64, m: f64) -> f64 {
    1.0 + 0.5 * (k - 1.0) * m * m
}

/// Total over static pressure, without losses.
pub fn rest_pressure(k: f64, m: f64) -> f64 {
    rest_temperature(k, m).powf(k / (k - 1.0))
}

/// The area of a stream over that where it has the speed of sound.
pub fn area(k: f64, m: f64) -> f64 {
    let e = 0.5 * (k + 1.0) / (k - 1.0);
    (rest_temperature(k, m) / (0.5 * (k + 1.0))).powf(e) / m
}

/// The other way round: `m` below one or, if `fast`, above it. `None` for areas
/// below one.
pub fn mach_of_area(k: f64, ratio: f64, fast: bool) -> Option<f64> {
    if ratio.is_nan() || ratio < 1.0 {
        return None;
    }
    let (mut slow_end, mut far_end) = if fast { (1.0, 100.0) } else { (1.0, 1e-9) };
    for _ in 0..200 {
        let middle = 0.5 * (slow_end + far_end);
        if area(k, middle) < ratio {
            slow_end = middle;
        } else {
            far_end = middle;
        }
    }
    Some(0.5 * (slow_end + far_end))
}

/// The most that a throat of one square metre lets through, kg/s, from a reservoir
/// of this total pressure, Pa, and temperature, K.
pub fn choked_flow(k: f64, gas_constant: f64, pressure: f64, temperature: f64) -> f64 {
    let least = (2.0 / (k + 1.0)).powf(0.5 * (k + 1.0) / (k - 1.0));
    pressure * (k / (gas_constant * temperature)).sqrt() * least
}

/// Behind a shock that stands square to the stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shock {
    pub mach: f64,
    /// Static pressure behind over before.
    pub pressure: f64,
    pub density: f64,
    /// Total pressure behind over before.
    pub rest_pressure: f64,
}

/// `None` where the gas is slower than sound.
pub fn shock(k: f64, m: f64) -> Option<Shock> {
    if m.is_nan() || m < 1.0 {
        return None;
    }
    let square = m * m;
    let pressure = 1.0 + 2.0 * k / (k + 1.0) * (square - 1.0);
    let density = (k + 1.0) * square / ((k - 1.0) * square + 2.0);
    let mach = (rest_temperature(k, m) / (k * square - 0.5 * (k - 1.0))).sqrt();
    Some(Shock {
        mach,
        pressure,
        density,
        rest_pressure: pressure * rest_pressure(k, mach) / rest_pressure(k, m),
    })
}

/// The angle to the stream of the weak shock at an edge that turns it by `turn`
/// rad. `None`: it turns too much, and the shock stands off.
pub fn shock_angle(k: f64, m: f64, turn: f64) -> Option<f64> {
    let turns = |a: f64| {
        let square = (m * a.sin()).powi(2);
        let over = 2.0 / a.tan() * (square - 1.0);
        (over / (m * m * (k + (2.0 * a).cos()) + 2.0)).atan()
    };
    if m.is_nan() || m <= 1.0 {
        return None;
    }
    // From the angle of a mere sound wave up to the one that turns most.
    let mut angle = (1.0 / m).asin();
    let step = (FRAC_PI_2 - angle) / 1000.0;
    while turns(angle) < turn {
        angle += step;
        if angle > FRAC_PI_2 || turns(angle) < turns(angle - step) {
            return None;
        }
    }
    let (mut low, mut high) = (angle - step, angle);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if turns(middle) < turn {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low.clamp(0.0, PI))
}

#[cfg(test)]
#[path = "../gas_hand_tests.rs"]
mod tests;
