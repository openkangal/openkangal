// SPDX-License-Identifier: AGPL-3.0-or-later
//! The load ratings of a ball bearing estimated from its balls, by the
//! theory behind ISO 281 (Lundberg and Palmgren) and ISO 76 (Hertz). Makers
//! publish values of their own; these are for a first choice.

use std::f64::consts::PI;

/// The groove's radius over the ball's diameter.
pub const GROOVE: f64 = 0.52;
/// What better steel gives beyond the theory of 1947.
const STEEL_OF_TODAY: f64 = 1.3;
/// The pressure at the most loaded ball that leaves a lasting dent of a
/// ten-thousandth of its diameter, MPa.
const DENT: f64 = 4200.0;
/// Young's modulus over 1 - ν², MPa.
const STIFFNESS: f64 = 206_000.0 / 0.91;

/// A row of balls.
pub struct Balls {
    /// Diameter of a ball and of the circle of their middles, mm.
    pub ball: f64,
    pub circle: f64,
    pub count: usize,
    /// Contact angle, radians.
    pub angle: f64,
}

impl Balls {
    /// Radial force for a life of a million turns, N.
    pub fn dynamic(&self) -> f64 {
        let g = self.ball * self.angle.cos() / self.circle;
        let rings = 1.04 * ((1.0 - g) / (1.0 + g)).powf(1.72);
        let shape = (1.0 + rings.powf(10.0 / 3.0)).powf(-0.3);
        let speed = g.powf(0.3) * (1.0 - g).powf(1.39) / (1.0 + g).powf(1.0 / 3.0);
        let osculation = (2.0 * GROOVE / (2.0 * GROOVE - 1.0)).powf(0.41);
        let factor = 39.9 * shape * speed * osculation;
        STEEL_OF_TODAY
            * factor
            * self.angle.cos().powf(0.7)
            * (self.count as f64).powf(2.0 / 3.0)
            * self.ball.powf(1.8)
    }

    /// Radial force at rest, N: the most loaded ball carries five times the
    /// mean.
    pub fn at_rest(&self) -> f64 {
        self.count as f64 * self.angle.cos() * self.dent_force() / 5.0
    }

    /// The force on one ball that presses it into the inner groove with
    /// [`DENT`]; the contact ellipse by the formulas of Brewe and Hamrock.
    fn dent_force(&self) -> f64 {
        let g = self.ball * self.angle.cos() / self.circle;
        let along = 0.5 * self.ball * (1.0 - g);
        let across = self.ball / (2.0 - 1.0 / GROOVE);
        let ratio = across / along;
        let long = 1.0339 * ratio.powf(0.636);
        let integral = 1.0003 + 0.5968 / ratio;
        let radius = 1.0 / (1.0 / along + 1.0 / across);
        // Force = pressure * pi * Dx * Dy / 6, both widths of the ellipse
        // growing as its cube root.
        let widths = 4.0
            * (6.0 * integral * radius / (PI * STIFFNESS)).powf(2.0 / 3.0)
            * long.powf(4.0 / 3.0)
            / long;
        (DENT * PI * widths / 6.0).powi(3)
    }
}
