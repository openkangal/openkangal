// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two curved bodies pressed on each other, by Hertz: a ball in its groove
//! touches in an ellipse, a roller on its race along a line
//! (docs/design/bearings.md, "Contact").

use std::f64::consts::PI;

/// What a ball or a ring is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    /// MPa.
    pub young: f64,
    pub poisson: f64,
    /// t/mm³.
    pub density: f64,
}

/// Hardened bearing steel.
pub const STEEL: Solid = Solid {
    young: 206_000.0,
    poisson: 0.3,
    density: 7.8e-9,
};

/// Silicon nitride, the usual ceramic of balls.
pub const CERAMIC: Solid = Solid {
    young: 310_000.0,
    poisson: 0.27,
    density: 3.2e-9,
};

impl Solid {
    /// What the material gives: `(1 - ν²)/E`.
    fn gives(&self) -> f64 {
        (1.0 - self.poisson * self.poisson) / self.young
    }
}

/// How two bodies touch: `force = stiffness · approach ^ exponent`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Contact {
    pub stiffness: f64,
    pub exponent: f64,
    /// The largest pressure under a force of 1 N; it grows with
    /// `force ^ rise`.
    pressure: f64,
    rise: f64,
    /// Of a line that does not carry evenly.
    pub profile: Option<Profile>,
}

/// What lies along a line contact: cut into slices, each carries its part of
/// the even one for its own approach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Profile {
    pub length: f64,
    /// Of roller and race against each other, radians.
    pub tilt: f64,
    /// How much thinner the roller is at its ends, mm on each side; it falls
    /// off with the square of the way from its middle.
    pub crown: f64,
}

const SLICES: usize = 50;

impl Profile {
    /// The middle of each slice from the middle of the roller, and how much
    /// nearer the race is there.
    fn slices(self) -> impl Iterator<Item = (f64, f64)> {
        (0..SLICES).map(move |k| {
            let part = (k as f64 + 0.5) / SLICES as f64 - 0.5;
            let at = part * self.length;
            (at, self.tilt * at - 4.0 * self.crown * part * part)
        })
    }
}

impl Contact {
    /// A point contact; `flat` and `steep` are the curvatures of the two
    /// bodies added up along the ellipse and across it, 1/mm.
    pub fn point(a: &Solid, b: &Solid, flat: f64, steep: f64) -> Contact {
        let give = a.gives() + b.gives();
        let e = Ellipse::of(flat, steep);
        // Half the long side under 1 N; both sides grow as the cube root.
        let long = (3.0 * e.bent * give / (PI * flat)).cbrt();
        let approach = 1.5 * e.first * give / (PI * long);
        Contact {
            stiffness: approach.powf(-1.5),
            exponent: 1.5,
            pressure: 1.5 / (PI * long * long * e.slender),
            rise: 1.0 / 3.0,
            profile: None,
        }
    }

    /// A line contact of this length; `steep` is the curvature of the two
    /// bodies added up across it. The approach by Palmgren: what is far from
    /// the line gives too, for which Hertz has no answer.
    pub fn line(a: &Solid, b: &Solid, steep: f64, length: f64) -> Contact {
        let give = a.gives() + b.gives();
        let approach = 3.81 * (give / PI).powf(0.9) / length.powf(0.8);
        Contact {
            stiffness: approach.powf(-10.0 / 9.0),
            exponent: 10.0 / 9.0,
            pressure: (steep / (PI * give * length)).sqrt(),
            rise: 0.5,
            profile: None,
        }
    }

    /// Slice by slice: where it is and what it carries.
    fn parts(&self, p: Profile, approach: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        let part = self.stiffness / SLICES as f64;
        p.slices()
            .map(move |(at, more)| (at, part * (approach + more).max(0.0).powf(self.exponent)))
    }

    pub fn force(&self, approach: f64) -> f64 {
        if let Some(p) = self.profile {
            return self.parts(p, approach).map(|s| s.1).sum();
        }
        self.stiffness * approach.max(0.0).powf(self.exponent)
    }

    /// How the force grows with the approach.
    pub fn slope(&self, approach: f64) -> f64 {
        if let Some(p) = self.profile {
            let even = self.exponent * self.stiffness / SLICES as f64;
            let own = |more: f64| (approach + more).max(0.0).powf(self.exponent - 1.0);
            return p.slices().map(|s| even * own(s.1)).sum();
        }
        self.exponent * self.stiffness * approach.max(0.0).powf(self.exponent - 1.0)
    }

    /// The work done on the way.
    pub fn energy(&self, approach: f64) -> f64 {
        if let Some(p) = self.profile {
            let own = p.slices().zip(self.parts(p, approach));
            let work = own.map(|((_, more), (_, force))| force * (approach + more).max(0.0));
            return work.sum::<f64>() / (self.exponent + 1.0);
        }
        self.force(approach) * approach.max(0.0) / (self.exponent + 1.0)
    }

    /// The approach under `force`.
    pub fn approach(&self, force: f64) -> f64 {
        let even = (force / self.stiffness).powf(1.0 / self.exponent);
        let Some(p) = self.profile.filter(|_| force > 0.0) else {
            return even;
        };
        // Between the slice that is nearest and the one that is farthest.
        let least = p.slices().map(|s| s.1).fold(f64::INFINITY, f64::min);
        let most = p.slices().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
        let (mut low, mut high) = (even - most, even - least);
        for _ in 0..60 {
            let x = 0.5 * (low + high);
            if self.force(x) < force {
                low = x;
            } else {
                high = x;
            }
        }
        0.5 * (low + high)
    }

    /// How much thinner a roller is at its ends, mm.
    pub fn crown(&self) -> f64 {
        self.profile.map_or(0.0, |p| p.crown)
    }

    /// The moment about the middle of the line that a tilt asks for, N·mm.
    pub fn moment(&self, force: f64) -> f64 {
        let Some(p) = self.profile.filter(|_| force > 0.0) else {
            return 0.0;
        };
        let parts = self.parts(p, self.approach(force));
        parts.map(|(at, force)| at * force).sum()
    }

    /// The even force that tires the race as much as this one: each slice has a
    /// life of its own, and all are to last (the powers 4 and 9/8 of the life of
    /// lines).
    pub fn tires_as(&self, force: f64) -> f64 {
        let Some(p) = self.profile.filter(|_| force > 0.0) else {
            return force;
        };
        let parts = self.parts(p, self.approach(force));
        let sum: f64 = parts.map(|s| s.1.powf(4.5)).sum();
        (SLICES as f64).powf(7.0 / 9.0) * sum.powf(2.0 / 9.0)
    }

    /// The largest pressure under `force`, MPa.
    pub fn pressure(&self, force: f64) -> f64 {
        let felt = match self.profile.filter(|_| force > 0.0) {
            // As a whole line would press that carries like the worst slice.
            Some(p) => {
                let parts = self.parts(p, self.approach(force));
                SLICES as f64 * parts.map(|s| s.1).fold(0.0, kangal_field::larger)
            }
            None => force,
        };
        self.pressure * felt.powf(self.rise)
    }

    /// The force that presses with `pressure` at most.
    pub fn force_of(&self, pressure: f64) -> f64 {
        (pressure / self.pressure).powf(1.0 / self.rise)
    }
}

/// The shape of a contact ellipse and the integrals it comes from.
struct Ellipse {
    /// Its short side over its long one.
    slender: f64,
    /// The complete elliptic integral of the first kind.
    first: f64,
    /// `(first - second) / (1 - slender²)`.
    bent: f64,
}

impl Ellipse {
    /// For the curvatures along and across it.
    fn of(flat: f64, steep: f64) -> Ellipse {
        let wanted = (steep / flat).max(1.0);
        // The ratio of the curvatures falls as the ellipse gets rounder.
        let (mut thin, mut round) = (1e-6_f64, 1.0 - 1e-9);
        for _ in 0..100 {
            let middle = (thin * round).sqrt();
            if curvatures(middle) > wanted {
                thin = middle;
            } else {
                round = middle;
            }
        }
        let slender = (thin * round).sqrt();
        let (first, second) = integrals(slender);
        Ellipse {
            slender,
            first,
            bent: (first - second) / (1.0 - slender * slender),
        }
    }
}

/// The curvature across an ellipse over that along it.
fn curvatures(slender: f64) -> f64 {
    let (first, second) = integrals(slender);
    (second / (slender * slender) - first) / (first - second)
}

/// The complete elliptic integrals of the first and the second kind for an
/// ellipse of this slenderness, by the arithmetic-geometric mean.
fn integrals(slender: f64) -> (f64, f64) {
    let (mut a, mut g) = (1.0, slender);
    let mut lost = 0.5 * (1.0 - slender * slender);
    let mut weight = 1.0;
    while (a - g).abs() > 1e-15 * a && weight < 1e12 {
        let apart = 0.5 * (a - g);
        lost += weight * apart * apart;
        weight *= 2.0;
        (a, g) = (0.5 * (a + g), (a * g).sqrt());
    }
    let first = PI / (2.0 * a);
    (first, first * (1.0 - lost))
}

#[cfg(test)]
#[path = "contact_tests.rs"]
mod tests;
