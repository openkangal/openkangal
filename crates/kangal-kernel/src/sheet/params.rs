// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal parameters: K factor, bend allowance, corner relief and the
//! sides of material and bends.

use super::*;

/// The K factor: where the neutral fibre of a bend lies, as a fraction of
/// the thickness measured from the inner face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KFactor {
    /// The DIN 6935 rule in its usual formula, evaluated when used so that a
    /// change of `T` or `R` re-drives it: `log10(clamp(20·R/T, 1, 100)) / 4`.
    Din,
    /// A value in `0..=0.6`. Measured bends may lie above the middle of the
    /// thickness, mostly because their radius is not the one that was named.
    Value(f64),
}

impl KFactor {
    /// The DIN value for inner radius `radius` and thickness `thickness`.
    pub fn din(radius: f64, thickness: f64) -> f64 {
        (20.0 * radius / thickness).clamp(1.0, 100.0).log10() / 4.0
    }

    /// The factor for a bend of inner radius `radius` in a sheet `thickness`
    /// thick.
    pub fn value(self, radius: f64, thickness: f64) -> f64 {
        match self {
            KFactor::Din => KFactor::din(radius, thickness),
            KFactor::Value(k) => k,
        }
    }

    pub(super) fn validate(self) -> Result<(), SheetError> {
        match self {
            KFactor::Value(k) if !(0.0..=0.6).contains(&k) => Err(SheetError::BadValue(
                "the K factor must lie between 0 and 0.6",
            )),
            _ => Ok(()),
        }
    }
}

/// The developed length of a bend that turns the sheet by `angle`
/// (radians): the length of its neutral fibre, `angle·(R + K·T)`.
pub fn bend_allowance(angle: f64, radius: f64, thickness: f64, k: f64) -> f64 {
    angle * (radius + k * thickness)
}

/// How the corner of a wall is relieved where two of its bends meet
/// (docs/design/sheetmetal-corners.md). The support is cut back to both
/// tangent lines, so its corner lies where they cross; the bend made first
/// is shortened to that corner and its wall keeps its length, so it runs
/// on past its bend over the relief. A relief of size `s` then notches the
/// corner, and both bends end where the notch meets their edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerRelief {
    /// No relief: the bends end at the corner of the cut-back support.
    None,
    /// A square (a parallelogram at an oblique corner) of side `s`.
    Square(f64),
    /// A quarter round of radius `s` about the corner.
    Round(f64),
    /// A circle of radius `s` tangent to both edges, beyond the corner: a
    /// keyhole whose round end lies in the support.
    TearDrop(f64),
}

impl CornerRelief {
    pub(super) fn size(self) -> f64 {
        match self {
            CornerRelief::None => 0.0,
            CornerRelief::Square(s) | CornerRelief::Round(s) | CornerRelief::TearDrop(s) => s,
        }
    }

    pub(super) fn validate(self) -> Result<(), SheetError> {
        let s = self.size();
        if self != CornerRelief::None && !(s.is_finite() && s > LINEAR) {
            return Err(SheetError::BadValue(
                "the corner relief size must be greater than 0",
            ));
        }
        Ok(())
    }
}

/// The sheet metal parameters a part's walls and bends use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetParams {
    /// `T`, > 0.
    pub thickness: f64,
    /// Default inner bend radius `R`, > 0.
    pub bend_radius: f64,
    pub k_factor: KFactor,
    /// The relief of a corner where two bends of a wall meet.
    pub corner: CornerRelief,
}

impl Default for SheetParams {
    /// The defaults: T = 2 mm, R = 4 mm, DIN K factor, no automatic
    /// corner relief.
    fn default() -> Self {
        SheetParams::new(2.0, 4.0)
    }
}

impl SheetParams {
    pub fn new(thickness: f64, bend_radius: f64) -> SheetParams {
        SheetParams {
            thickness,
            bend_radius,
            k_factor: KFactor::Din,
            corner: CornerRelief::None,
        }
    }

    pub fn with_k_factor(mut self, k_factor: KFactor) -> SheetParams {
        self.k_factor = k_factor;
        self
    }

    pub fn with_corner(mut self, corner: CornerRelief) -> SheetParams {
        self.corner = corner;
        self
    }

    /// The K factor of a bend with the default radius.
    pub fn k(&self) -> f64 {
        self.k_factor.value(self.bend_radius, self.thickness)
    }

    pub fn validate(&self) -> Result<(), SheetError> {
        if !(self.thickness.is_finite() && self.thickness > LINEAR) {
            return Err(SheetError::BadValue("the thickness must be greater than 0"));
        }
        if !(self.bend_radius.is_finite() && self.bend_radius > LINEAR) {
            return Err(SheetError::BadValue(
                "the bend radius must be greater than 0",
            ));
        }
        self.corner.validate()?;
        self.k_factor.validate()
    }
}

/// Where a plate's material lies relative to its profile plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialSide {
    /// Along the plane normal (the sketch on the plate's bottom face).
    Positive,
    /// Against the plane normal.
    Negative,
    /// Half on each side (the sketch in the middle of the thickness).
    Symmetric,
}

/// The side of a support wall's plane normal a wall on edge turns to: the
/// bend's inner side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BendSide {
    Positive,
    Negative,
}

impl BendSide {
    pub(super) fn sign(self) -> f64 {
        match self {
            BendSide::Positive => 1.0,
            BendSide::Negative => -1.0,
        }
    }
}
