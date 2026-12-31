// SPDX-License-Identifier: AGPL-3.0-or-later
//! The simple formulas a result is checked with by hand. Each works in any
//! consistent units (N, mm, t, MPa, s: a force in t mm/s² is 1 N); angular
//! frequencies are in rad/s, natural frequencies in Hz.

use std::f64::consts::{PI, TAU};

/// How the ends of a column are held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    ClampedFree,
    Hinged,
    ClampedHinged,
    Clamped,
}

impl Ends {
    /// The length of a hinged column that buckles at the same force, over the
    /// real length.
    pub fn effective_length(self) -> f64 {
        match self {
            Ends::ClampedFree => 2.0,
            Ends::Hinged => 1.0,
            Ends::ClampedHinged => 0.699_156,
            Ends::Clamped => 0.5,
        }
    }
}

/// The force at which a slender column gives way, `pi² E I / (k l)²`.
/// L. Euler 1757; Timoshenko and Gere, Theory of Elastic Stability, 2.1.
pub fn euler_column(young: f64, second_moment: f64, length: f64, ends: Ends) -> f64 {
    let free = ends.effective_length() * length;
    PI * PI * young * second_moment / (free * free)
}

/// The stress at which a long plate on four supports buckles under a pressure
/// along it, `4 pi² E (t / b)² / (12 (1 - nu²))`. Timoshenko and Gere, 9.2.
pub fn plate_in_compression(young: f64, poisson: f64, thickness: f64, width: f64) -> f64 {
    PI * PI * young * (thickness / width).powi(2) / (3.0 * (1.0 - poisson * poisson))
}

/// The frequency of one mass on a spring, Hz.
pub fn one_mass(stiffness: f64, mass: f64) -> f64 {
    (stiffness / mass).sqrt() / TAU
}

/// How many times further a mass moves under a force that swings with `ratio`
/// times its natural frequency than under the same force at rest. Den Hartog,
/// Mechanical Vibrations, 2.9.
pub fn magnification(ratio: f64, damping: f64) -> f64 {
    1.0 / (1.0 - ratio * ratio).hypot(2.0 * damping * ratio)
}

/// The root mean square of the acceleration of one mass on a base with the
/// even spectral density `density` (per Hz): `sqrt(pi f density / (4 z))`.
/// J. W. Miles, Journal of the Aeronautical Sciences 21 (1954).
pub fn miles(frequency: f64, damping: f64, density: f64) -> f64 {
    (PI * frequency * density / (4.0 * damping)).sqrt()
}

/// The first frequencies of a slender beam clamped at one end, Hz, for mode 1,
/// 2 or 3; `None` beyond. Euler and Bernoulli; Timoshenko, Vibration
/// Problems in Engineering.
pub fn cantilever(
    mode: usize,
    bending_stiffness: f64,
    mass_per_length: f64,
    length: f64,
) -> Option<f64> {
    let root: f64 = *[1.875_104_1, 4.694_091_1, 7.854_757_4].get(mode.checked_sub(1)?)?;
    let unit = (bending_stiffness / mass_per_length).sqrt() / (length * length);
    Some(root * root * unit / TAU)
}

/// The frequency of a taut hinged beam in `waves` half waves, Hz; without
/// stiffness that of a string.
pub fn taut_beam(
    waves: usize,
    tension: f64,
    bending_stiffness: f64,
    mass_per_length: f64,
    length: f64,
) -> f64 {
    let k = waves as f64 * PI / length;
    k * ((tension + k * k * bending_stiffness) / mass_per_length).sqrt() / TAU
}

/// The critical speed (rad/s) of a disc of `mass` at the place `at` of a
/// slender shaft on two hinges, on bearings with the stiffness `bearing`
/// each: the simple rotor of Jeffcott (1919). `f64::INFINITY` for a stiff
/// bearing.
pub fn simple_rotor(bending_stiffness: f64, length: f64, at: f64, mass: f64, bearing: f64) -> f64 {
    let (a, b) = (at, length - at);
    let shaft = a * a * b * b / (3.0 * bending_stiffness * length);
    let bearings = ((b / length).powi(2) + (a / length).powi(2)) / bearing;
    1.0 / (mass * (shaft + bearings)).sqrt()
}

/// How far a disc whose centre of mass is off by `eccentricity` whirls at
/// `ratio` times its critical speed. Den Hartog, 6.2.
pub fn unbalance(eccentricity: f64, ratio: f64, damping: f64) -> f64 {
    eccentricity * ratio * ratio * magnification(ratio, damping)
}
