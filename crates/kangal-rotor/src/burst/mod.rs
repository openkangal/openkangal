// SPDX-License-Identifier: AGPL-3.0-or-later
//! At which speed a turning body bursts, and where it yields first
//! (docs/design/burst.md).
//!
//! Balance of one half of a body against the other gives the mean hoop
//! stress over its section whatever shape it has: `ρ ω² ∫ r dV / (2 π A)`
//! with A the section of the part that goes all the way round. Vanes,
//! spokes and keys pull but do not hold. A ductile body redistributes its
//! stress before it breaks, so it bursts when that mean reaches a part of the
//! tensile strength (Robinson 1944).

mod section;
#[cfg(test)]
mod tests;

pub use section::{OpenSurface, Section};

use std::f64::consts::PI;

/// The part of the tensile strength at which sound discs burst at the
/// earliest: 0.76 to 1.0 in the 10 inch discs of NACA TN 1667 (1948),
/// figure 11, solid and with a hole, of steel, nickel, copper and aluminium
/// alloys with 3 to 53 % elongation.
pub const EARLIEST: f64 = 0.75;

/// kg/m³ times mm² per s² to MPa.
const TO_MPA: f64 = 1e-12;

/// One body that turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    pub section: Section,
    /// kg/m³.
    pub density: f64,
    /// MPa.
    pub tensile: f64,
}

/// rad/s of 1/min.
fn omega(speed: f64) -> f64 {
    speed * PI / 30.0
}

impl Turning {
    /// The force that pulls its two halves apart, N, on one of the two cuts,
    /// at `speed` 1/min.
    fn pull(&self, speed: f64) -> f64 {
        TO_MPA * self.density * omega(speed).powi(2) * self.section.moment / (2.0 * PI)
    }

    /// The mean hoop stress, MPa; infinite when nothing goes all round.
    pub fn mean_hoop(&self, speed: f64) -> f64 {
        self.pull(speed) / self.section.ring
    }
}

/// Bodies that hold together, with something more that they carry.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub bodies: Vec<Turning>,
    /// kg of what is fixed to them, and its distance from the axis, mm.
    pub carried: (f64, f64),
    /// The part of the tensile strength the mean hoop stress may reach.
    pub factor: f64,
}

impl Set {
    fn pull(&self, speed: f64) -> f64 {
        let (mass, radius) = self.carried;
        // 1e-3: kg mm/s² to N.
        let more = 1e-3 * mass * radius * omega(speed).powi(2) / (2.0 * PI);
        self.bodies.iter().map(|b| b.pull(speed)).sum::<f64>() + more
    }

    /// Everything over the whole section, MPa.
    pub fn mean_hoop(&self, speed: f64) -> f64 {
        self.pull(speed) / self.bodies.iter().map(|b| b.section.ring).sum::<f64>()
    }

    /// The speed, 1/min, at which the whole section is used up; 0 when nothing
    /// goes all the way round.
    pub fn burst_speed(&self) -> f64 {
        let own = |b: &Turning| self.factor * b.tensile * b.section.ring;
        let holds: f64 = self.bodies.iter().map(own).sum();
        // The pull goes with the square of the speed.
        (holds / self.pull(1.0)).sqrt()
    }

    /// The same of body `i` when no other one helps it; 0 when it does not go
    /// all the way round.
    pub fn burst_alone(&self, i: usize) -> f64 {
        let b = &self.bodies[i];
        (self.factor * b.tensile / b.mean_hoop(1.0)).sqrt()
    }
}

/// How many times the stress `spin` can come on top of `stays` until von
/// Mises reaches `limit`; 0 when `stays` is there already, infinite without
/// any stress. Tensors as `xx yy zz yz xz xy`.
pub fn times_to(limit: f64, stays: &[f64; 6], spin: &[f64; 6]) -> f64 {
    // von Mises² is a quadratic form, so it is a parabola over the factor.
    let (a, b, c) = (
        form(spin, spin),
        2.0 * form(stays, spin),
        form(stays, stays) - limit * limit,
    );
    if c >= 0.0 {
        return 0.0;
    }
    if a <= 0.0 {
        return f64::INFINITY;
    }
    let root = (b * b - 4.0 * a * c).sqrt();
    // The one of the two ways to write it that does not cancel.
    if b > 0.0 {
        -2.0 * c / (b + root)
    } else {
        (root - b) / (2.0 * a)
    }
}

/// The product that gives von Mises² of a tensor with itself.
fn form(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let normal: f64 = (0..3).map(|i| a[i] * b[i]).sum();
    let mixed: f64 = (0..3)
        .map(|i| {
            let j = (i + 1) % 3;
            0.5 * (a[i] * b[j] + a[j] * b[i])
        })
        .sum();
    let shear: f64 = (3..6).map(|i| a[i] * b[i]).sum();
    normal - mixed + 3.0 * shear
}
