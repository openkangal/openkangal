// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a gas does close to a wall, where it sticks and takes the wall's
//! temperature. Always in kg, m, s, Pa, whatever the units of the mesh.
//! Design: `docs/design/sound.md`, "Narrow passages".

use kangal_linsolve::c64;
use std::f64::consts::TAU;

/// Heat capacities of air over each other.
const KAPPA: f64 = 1.4;
/// Prandtl number of air.
const PRANDTL: f64 = 0.71;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    pub density: f64,
    pub speed: f64,
    /// Pa s.
    pub viscosity: f64,
    /// Heat capacity at one pressure over that at one volume.
    pub kappa: f64,
    /// The Prandtl number.
    pub prandtl: f64,
}

impl Gas {
    /// Dry air at `celsius` and `pressure` Pa. The viscosity follows W.
    /// Sutherland's law with the usual numbers for air.
    pub fn air(celsius: f64, pressure: f64) -> Gas {
        let own = crate::Medium::air(celsius, pressure);
        let kelvin = celsius + 273.15;
        Gas {
            density: own.density,
            speed: own.speed,
            viscosity: 1.716e-5 * (kelvin / 273.15).powf(1.5) * (273.15 + 110.4) / (kelvin + 110.4),
            kappa: KAPPA,
            prandtl: PRANDTL,
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        let all = [self.density, self.speed, self.viscosity, self.prandtl];
        all.iter().all(|v| *v > 0.0 && v.is_finite()) && self.kappa > 1.0
    }

    /// Density times speed of sound.
    pub fn impedance(&self) -> f64 {
        self.density * self.speed
    }

    /// Angular frequency over the kinematic viscosity, 1/m².
    pub(crate) fn turns(&self, frequency: f64) -> f64 {
        TAU * frequency * self.density / self.viscosity
    }

    /// How thick the layer is that sticks to a wall, m.
    pub fn layer(&self, frequency: f64) -> f64 {
        (2.0 / self.turns(frequency)).sqrt()
    }

    /// The part of the resistance of a wall along which this gas swings, Pa s/m.
    pub(crate) fn rubbing(&self, frequency: f64) -> f64 {
        0.5 * (2.0 * self.viscosity * TAU * frequency * self.density).sqrt()
    }
}

/// The section a gas swings through, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    Round { radius: f64 },
    Slit { width: f64 },
}

impl Section {
    /// The mean of the motion over the section, over that without rubbing;
    /// `x` is the frequency over what spreads, 1/m².
    pub(crate) fn mean(self, x: f64) -> c64 {
        let one = c64::new(1.0, 0.0);
        match self {
            Section::Round { radius } => {
                let z = c64::new(0.0, -x).sqrt() * radius;
                one - bessel_ratio(z) * 2.0 / z
            }
            Section::Slit { width } => {
                let z = c64::new(0.0, x).sqrt() * (0.5 * width);
                // Far from both walls the tangent has reached one.
                let tangent = if z.re > 20.0 { one } else { z.tanh() };
                one - tangent / z
            }
        }
    }

    pub(crate) fn is_usable(self) -> bool {
        let size = match self {
            Section::Round { radius } => radius,
            Section::Slit { width } => width,
        };
        size > 0.0 && size.is_finite()
    }
}

/// Beyond this size of `z` the two functions differ by a turn only.
const FAR: f64 = 20.0;

/// `J1(z) / J0(z)` of a complex `z` off the real line.
fn bessel_ratio(z: c64) -> c64 {
    if z.norm() > FAR {
        // The next term of the long series, which is 1/(2 z).
        let turn = c64::new(0.0, if z.im < 0.0 { 1.0 } else { -1.0 });
        return -turn * (c64::new(1.0, 0.0) + turn / (z * 2.0));
    }
    let square = -(z * z) / 4.0;
    let one = c64::new(1.0, 0.0);
    let (mut zero, mut first) = (one, one);
    let (mut a, mut b) = (one, one);
    for m in 1..100 {
        let m = f64::from(m);
        a = a * square / (m * m);
        b = b * square / (m * (m + 1.0));
        zero += a;
        first += b;
        if a.norm() < 1e-17 * zero.norm() {
            break;
        }
    }
    first * z * 0.5 / zero
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both ways to the ratio meet where one takes over from the other.
    #[test]
    fn the_long_way_goes_on_from_the_series() {
        for turn in [-0.25, 0.25] {
            let at = |size: f64| bessel_ratio(c64::from_polar(size, turn * std::f64::consts::PI));
            let (near, far) = (at(19.999), at(20.001));
            assert!((near - far).norm() < 2e-3, "{near} {far}");
        }
        // Of a real z, from any table.
        let known = 0.440_050_585_7 / 0.765_197_686_6;
        assert!((bessel_ratio(c64::new(1.0, 0.0)).re - known).abs() < 1e-9);
    }
}
