// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges prepared for a butt weld.

use std::f64::consts::FRAC_PI_2;

/// The form of the groove.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Groove {
    /// The plates as they are cut.
    #[default]
    Square,
    /// Both plates bevelled.
    V,
    /// Both plates from both sides, the land in the middle.
    DoubleV,
    /// One plate bevelled.
    HalfV,
    /// One plate with a round root.
    J,
    /// Both plates with a round root.
    U,
}

impl Groove {
    pub const ALL: [Groove; 6] = [
        Groove::Square,
        Groove::V,
        Groove::DoubleV,
        Groove::HalfV,
        Groove::J,
        Groove::U,
    ];

    /// The angle to start from: the whole one of a V, that of one plate for the
    /// others, rad.
    pub fn usual_angle(self) -> f64 {
        let degrees: f64 = match self {
            Groove::V | Groove::DoubleV => 60.0,
            Groove::HalfV => 45.0,
            Groove::J | Groove::U => 8.0,
            Groove::Square => 0.0,
        };
        degrees.to_radians()
    }
}

/// The sizes of a groove, mm and rad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prepared {
    pub groove: Groove,
    pub gap: f64,
    /// The blunt part of the edge.
    pub land: f64,
    /// Of a V the whole angle, else that of one plate.
    pub angle: f64,
    /// Of the root of a J or U.
    pub radius: f64,
}

impl Prepared {
    /// The section of the seam through plates `t` thick, mm2, its faces flush.
    /// `None`: the groove cannot be made in them.
    pub fn area(&self, t: f64) -> Option<f64> {
        let (g, h) = (self.gap, t - self.land);
        let sound = [g, self.land, self.angle, self.radius];
        if !sound.iter().all(|v| v.is_finite() && *v >= 0.0) || t <= 0.0 || h < 0.0 {
            return None;
        }
        let whole = matches!(self.groove, Groove::V | Groove::DoubleV);
        let lean = if whole { 0.5 * self.angle } else { self.angle };
        if lean >= FRAC_PI_2 - 1e-3 {
            return None;
        }
        let beyond = match self.groove {
            Groove::Square => 0.0,
            Groove::V => h * h * lean.tan(),
            Groove::DoubleV => 0.5 * h * h * lean.tan(),
            Groove::HalfV => 0.5 * h * h * lean.tan(),
            Groove::J => self.round_side(h)?,
            Groove::U => 2.0 * self.round_side(h)?,
        };
        Some(g * t + beyond)
    }

    /// What one plate with a round root loses above the land over the height
    /// `h`: the arc begins level, the flank leaves it as a tangent.
    fn round_side(&self, h: f64) -> Option<f64> {
        let (r, b) = (self.radius, self.angle);
        let above = h - r * (1.0 - b.sin());
        let arc = 0.5 * r * r * (FRAC_PI_2 - b - b.sin() * b.cos());
        (above >= 0.0).then(|| arc + r * b.cos() * above + 0.5 * above * above * b.tan())
    }
}
