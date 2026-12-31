// SPDX-License-Identifier: AGPL-3.0-or-later
//! Simple formulas to check an impact by hand. Each names its source and what
//! it assumes. Any units that go together.

use std::f64::consts::PI;

/// The speed of a wave along a slender bar, `sqrt(E / rho)`.
///
/// Source: Saint-Venant; Kolsky, Stress Waves in Solids, 1953.
pub fn bar_wave(young: f64, density: f64) -> f64 {
    (young / density).sqrt()
}

/// The stress a bar feels when its end is suddenly given the speed `speed`,
/// `rho c v`; half of it when two equal bars meet with the difference `speed`.
///
/// Source: as [`bar_wave`]; elastic, slender.
pub fn wave_stress(young: f64, density: f64, speed: f64) -> f64 {
    (young * density).sqrt() * speed
}

/// How long a bar stays on a rigid wall: the wave goes to its free end and
/// back, `2 L / c`.
///
/// Source: as [`bar_wave`].
pub fn bar_contact_time(young: f64, density: f64, length: f64) -> f64 {
    2.0 * length / bar_wave(young, density)
}

/// The speed from which a bar that hits a rigid wall starts to yield,
/// `Y / (rho c)`.
///
/// Source: as [`bar_wave`].
pub fn yield_speed(young: f64, density: f64, stress: f64) -> f64 {
    stress / (young * density).sqrt()
}

/// The length of a bar of ideally plastic material after it hit a rigid wall
/// without friction, over its length before. All energy of a slice goes into
/// flow at a plastic front that starts at the wall; there the strain `e` of
/// the section satisfies `-ln(1 - e) - e = rho v² / (2 Y)`, and the length is
/// `(1 - e) (1 - ln(1 - e))`.
///
/// Source: Hawkyard, International Journal of Mechanical Sciences 11 (1969),
/// as given and compared with simulations in OSTI 2378008, equation 17.
/// No elastic part, no hardening: a bar that hardens stays longer.
pub fn bar_shortened(density: f64, speed: f64, stress: f64) -> f64 {
    let work = density * speed * speed / (2.0 * stress);
    // By `y = -ln(1 - e)`: y - 1 + exp(-y) = work, which rises with y.
    let (mut low, mut high) = (0.0, work + 1.0);
    for _ in 0..60 {
        let y: f64 = 0.5 * (low + high);
        if y - 1.0 + (-y).exp() < work {
            low = y;
        } else {
            high = y;
        }
    }
    (-low).exp() * (1.0 + low)
}

/// An elastic ball that hits a rigid flat floor: the largest force, the
/// largest approach and the time of contact. `[radius, mass]`,
/// `[young, poisson]` of the ball.
///
/// Source: Hertz 1882; Johnson, Contact Mechanics, 1985, section 11.4.
pub fn ball_on_floor([radius, mass]: [f64; 2], [young, poisson]: [f64; 2], speed: f64) -> [f64; 3] {
    // Force = k x^1.5.
    let k = 4.0 / 3.0 * young / (1.0 - poisson * poisson) * radius.sqrt();
    let most = (1.25 * mass * speed * speed / k).powf(0.4);
    // 2.9432: the integral of the motion over the approach.
    [k * most.powf(1.5), most, 2.943_2 * most / speed]
}

/// The largest deflection a mass that falls from `height` gives a spring,
/// over the one it gives at rest: `1 + sqrt(1 + 2 h / d)`, `d` the deflection
/// at rest.
///
/// Source: Timoshenko, Strength of Materials; the spring has no mass.
pub fn falling_weight(height: f64, at_rest: f64) -> f64 {
    1.0 + (1.0 + 2.0 * height / at_rest).sqrt()
}

/// The mass of a ball.
pub fn ball_mass(radius: f64, density: f64) -> f64 {
    4.0 / 3.0 * PI * radius.powi(3) * density
}
