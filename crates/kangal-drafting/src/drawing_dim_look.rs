// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a dimension is written beyond its text and tolerance
//! (docs/design/product-drawing-options.md): its decimals, a second value in
//! inches, the frame of an exact or a reference dimension, the side its arrows
//! are on, how a chamfer reads and how far stacked lines are apart. The
//! defaults add nothing.

use crate::drafting_symbols::arrow::ArrowPlacement;
use crate::drafting_symbols::dimension::{ChamferForm, RadiusForm};
use crate::drafting_symbols::slope::SlopeForm;
use crate::drafting_symbols::tolerance::{ValueFrame, ValueLook};
use serde::{Deserialize, Serialize};

fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// What the value is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredFrame {
    #[default]
    None,
    /// Boxed: theoretically exact.
    Exact,
    /// In parentheses: for reference only.
    Reference,
}

impl StoredFrame {
    pub const ALL: [StoredFrame; 3] = [
        StoredFrame::None,
        StoredFrame::Exact,
        StoredFrame::Reference,
    ];
    pub const KEYS: &'static [&'static str] =
        &["drw_value_plain", "drw_value_exact", "drw_value_reference"];
}

/// The side of the extension lines the arrows are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredSide {
    /// Inside when they fit.
    #[default]
    Auto,
    Inside,
    Outside,
}

impl StoredSide {
    pub const ALL: [StoredSide; 3] = [StoredSide::Auto, StoredSide::Inside, StoredSide::Outside];
    pub const KEYS: &'static [&'static str] =
        &["drw_arrows_auto", "drw_arrows_inside", "drw_arrows_outside"];
}

/// How a chamfer is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredChamfer {
    /// `2 × 45°`.
    #[default]
    LengthAngle,
    /// `2 × 3`.
    LengthLength,
    Length,
    Angle,
}

impl StoredChamfer {
    pub const ALL: [StoredChamfer; 4] = [
        StoredChamfer::LengthAngle,
        StoredChamfer::LengthLength,
        StoredChamfer::Length,
        StoredChamfer::Angle,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_chamfer_length_angle",
        "drw_chamfer_length_length",
        "drw_chamfer_length",
        "drw_chamfer_angle",
    ];

    pub fn form(self) -> ChamferForm {
        match self {
            StoredChamfer::LengthAngle => ChamferForm::LengthAngle,
            StoredChamfer::LengthLength => ChamferForm::LengthLength,
            StoredChamfer::Length => ChamferForm::Length,
            StoredChamfer::Angle => ChamferForm::Angle,
        }
    }
}

/// How a slope or a taper is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredSlope {
    /// `1:10`.
    #[default]
    Ratio,
    Percent,
    Angle,
}

impl StoredSlope {
    pub const ALL: [StoredSlope; 3] =
        [StoredSlope::Ratio, StoredSlope::Percent, StoredSlope::Angle];
    pub const KEYS: &'static [&'static str] =
        &["drw_slope_ratio", "drw_slope_percent", "drw_slope_angle"];

    pub fn form(self) -> SlopeForm {
        match self {
            StoredSlope::Ratio => SlopeForm::Ratio,
            StoredSlope::Percent => SlopeForm::Percent,
            StoredSlope::Angle => SlopeForm::Angle,
        }
    }
}

/// How the line of a radius runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredRadius {
    /// From the centre when the text is inside, else from the outside.
    #[default]
    Auto,
    /// Always from the centre.
    Centre,
    /// Only the end with the arrow.
    Arrow,
    /// With a kink: the centre lies far away.
    Kinked,
}

impl StoredRadius {
    pub const ALL: [StoredRadius; 4] = [
        StoredRadius::Auto,
        StoredRadius::Centre,
        StoredRadius::Arrow,
        StoredRadius::Kinked,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_radius_auto",
        "drw_radius_centre",
        "drw_radius_arrow",
        "drw_radius_kinked",
    ];

    pub fn form(self) -> RadiusForm {
        match self {
            StoredRadius::Auto => RadiusForm::Auto,
            StoredRadius::Centre => RadiusForm::Centre,
            StoredRadius::Arrow => RadiusForm::Arrow,
            StoredRadius::Kinked => RadiusForm::Kinked,
        }
    }
}

/// The slant of extension lines that are to be slanted, degrees from the
/// dimension line.
pub const USUAL_SLANT: f64 = 60.0;
/// The least and the greatest slant.
pub const SLANTS: [f64; 2] = [20.0, 160.0];

/// The most decimals a value is written with.
pub const MAX_DECIMALS: u8 = 6;

/// How a dimension is written.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct DimLook {
    /// Decimals of the value; absent: two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// Trailing zeros are written.
    #[serde(default, skip_serializing_if = "is_default")]
    pub keep_zeros: bool,
    /// The length in inches too, in brackets, with this many decimals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inches: Option<u8>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub frame: StoredFrame,
    #[serde(default, skip_serializing_if = "is_default")]
    pub arrows: StoredSide,
    #[serde(default, skip_serializing_if = "is_default")]
    pub chamfer: StoredChamfer,
    #[serde(default, skip_serializing_if = "is_default")]
    pub slope: StoredSlope,
    /// Drawn half: one arrow, the line ending past the middle.
    #[serde(default, skip_serializing_if = "is_default")]
    pub half: bool,
    /// Paper mm between the lines of a stacked dimension; absent: 7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    /// The extension lines of a length are not square to its line but at this
    /// angle to it, degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slant: Option<f64>,
    /// The first, the second extension line is not drawn.
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_extension: [bool; 2],
    /// The text stands beside, on a leader from the dimension line.
    #[serde(default, skip_serializing_if = "is_default")]
    pub beside: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub radius: StoredRadius,
    /// Not in the second unit of the drawing.
    #[serde(default, skip_serializing_if = "is_default")]
    pub one_unit: bool,
}

impl DimLook {
    pub fn is_default(&self) -> bool {
        is_default(self)
    }

    /// Are its lines where they are without a word: square, both there, the
    /// text on the line?
    pub fn lines_as_usual(&self) -> bool {
        self.slant.is_none()
            && self.no_extension == [false; 2]
            && !self.beside
            && self.radius == StoredRadius::Auto
    }

    pub fn value(&self) -> ValueLook {
        ValueLook {
            decimals: self.decimals.map(|d| d.min(MAX_DECIMALS)),
            keep_zeros: self.keep_zeros,
            inches: self.inches.map(|d| d.min(MAX_DECIMALS)),
            one_unit: self.one_unit,
            frame: match self.frame {
                StoredFrame::None => ValueFrame::None,
                StoredFrame::Exact => ValueFrame::Exact,
                StoredFrame::Reference => ValueFrame::Reference,
            },
        }
    }

    pub fn placement(&self) -> ArrowPlacement {
        match self.arrows {
            StoredSide::Auto => ArrowPlacement::Auto,
            StoredSide::Inside => ArrowPlacement::Inside,
            StoredSide::Outside => ArrowPlacement::Outside,
        }
    }
}
