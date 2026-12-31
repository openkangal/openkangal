// SPDX-License-Identifier: AGPL-3.0-or-later
//! One measured bend. A shop knows it as the length of its arc, as what is
//! taken off the two legs, or as the place of the neutral layer in the
//! thickness, its K factor. All three say the same:
//!
//! ```text
//! S  = (R + T) tan(a/2)     from the corner of the outer faces to the bend
//! BA = a (R + K T)          the length of the arc
//! BD = 2 S - BA             the deduction: flat = A + B - BD
//! ```

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The largest K factor taken: more than this comes from a wrong reading.
pub const FACTOR_MOST: f64 = 0.6;
/// Above the middle of the thickness the neutral layer does not lie; a row
/// that says so was mostly measured with another radius than it names.
pub const FACTOR_HIGH: f64 = 0.5;
/// Below this angle (degrees) errors of reading are blown up.
const SMALL: f64 = 30.0;

/// What the value of a row is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    /// The length of the bend, laid flat, mm.
    Length,
    /// What is taken off the sum of the two legs, mm.
    #[default]
    Deduction,
    /// The K factor.
    Factor,
}

/// Where the legs of a deduction were measured to. Up to 90 degrees both are
/// the corner of the outer faces; beyond, they are far apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Legs {
    /// To the sharp corner where the two outer faces would meet.
    #[default]
    Sharp,
    /// To the outermost point of the bend.
    Outermost,
}

/// A bend that was measured, as the shop wrote it down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BendRow {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// T, mm.
    pub thickness: f64,
    /// R, inside, as it was measured, mm. 0: closed.
    pub radius: f64,
    /// How far the sheet turned, degrees.
    pub angle: f64,
    pub way: Way,
    pub value: f64,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub legs: Legs,
    /// The opening of the die it was bent on, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub die: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
}

fn is_usual(legs: &Legs) -> bool {
    *legs == Legs::default()
}

/// Why a row cannot be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    /// A thickness, a radius, an angle or a value is missing or impossible.
    Size,
    /// The outer faces do not meet at this angle: the legs of a deduction
    /// must be measured to the outermost point.
    Legs,
    /// Its K factor would lie outside 0 to [`FACTOR_MOST`].
    Factor,
}

/// What is odd about a row that can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remark {
    /// Its K factor is above [`FACTOR_HIGH`].
    High,
    /// Its angle is small.
    Small,
}

/// From where the legs are measured to, to the line the bend begins at.
pub fn set_back(thickness: f64, radius: f64, angle: f64, legs: Legs) -> f64 {
    match legs {
        Legs::Sharp => (radius + thickness) * (0.5 * angle).tan(),
        Legs::Outermost => radius + thickness,
    }
}

/// The length of a bend by its K factor; the angle in radians.
pub fn allowance(thickness: f64, radius: f64, angle: f64, k: f64) -> f64 {
    angle * (radius + k * thickness)
}

impl BendRow {
    /// Its angle in radians.
    pub fn turn(&self) -> f64 {
        self.angle.to_radians()
    }

    /// The length of the bend, mm.
    pub fn length(&self) -> Result<f64, Flaw> {
        let good = |v: f64, least: f64| v.is_finite() && v >= least;
        if !(good(self.thickness, 1e-3)
            && good(self.radius, 0.0)
            && good(self.angle, 0.1)
            && self.angle < 360.0
            && self.value.is_finite())
        {
            return Err(Flaw::Size);
        }
        let turn = self.turn();
        Ok(match self.way {
            Way::Length => self.value,
            Way::Factor => allowance(self.thickness, self.radius, turn, self.value),
            Way::Deduction => {
                if self.legs == Legs::Sharp && turn > PI - 1e-3 {
                    return Err(Flaw::Legs);
                }
                2.0 * set_back(self.thickness, self.radius, turn, self.legs) - self.value
            }
        })
    }

    /// The K factor it comes to.
    pub fn factor(&self) -> Result<f64, Flaw> {
        let length = self.length()?;
        let k = match self.way {
            Way::Factor => self.value,
            _ => (length / self.turn() - self.radius) / self.thickness,
        };
        match (-1e-9..=FACTOR_MOST + 1e-9).contains(&k) {
            true => Ok(k.clamp(0.0, FACTOR_MOST)),
            false => Err(Flaw::Factor),
        }
    }

    pub fn remark(&self) -> Option<Remark> {
        match self.factor() {
            Ok(k) if k > FACTOR_HIGH => Some(Remark::High),
            Ok(_) if self.angle < SMALL => Some(Remark::Small),
            _ => None,
        }
    }

    /// Do two rows tell the same bend?
    pub fn same_bend(&self, other: &BendRow) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        self.material == other.material
            && near(self.thickness, other.thickness)
            && near(self.radius, other.radius)
            && near(self.angle, other.angle)
    }
}
