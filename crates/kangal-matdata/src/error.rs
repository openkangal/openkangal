// SPDX-License-Identifier: AGPL-3.0-or-later
//! The named reasons why a material value is refused
//! (docs/design/material-data.md).

use crate::property::Property;
use crate::unit::{Dimension, Unit};
use std::fmt;

/// Why a value cannot be used. Temperatures are in kelvin.
#[derive(Clone, Debug, PartialEq)]
pub enum DataError {
    NotGiven,
    NoName,
    /// Marked as a value of a standard without naming the standard.
    NoSource,
    NotANumber,
    WrongUnit {
        unit: Unit,
        needed: Dimension,
    },
    /// A temperature at or below absolute zero, or not a number.
    BadTemperature(f64),
    EmptyTable,
    TableLengths {
        temperatures: usize,
        values: usize,
    },
    TemperaturesNotRising,
    OutsideTable {
        at: f64,
        min: f64,
        max: f64,
    },
    /// Not a value for each pair of two variables.
    GridShape {
        x: usize,
        y: usize,
    },
    GridNotRising,
    OutsideGrid {
        at: f64,
        min: f64,
        max: f64,
    },
    NotPositive(f64),
    Negative(f64),
    /// A share above the whole.
    AboveOne(f64),
    /// An exponent that has to be negative is not.
    NotFalling(f64),
    /// Of values that only mean something together this one is missing.
    PartMissing(&'static str),
    /// A name that the special law does not ask for.
    UnknownPart(String),
    /// Constants of two laws for one thing: which counts is not said.
    TwoLaws,
    /// Isotropic Poisson's ratio outside -1 to 0.5.
    PoissonRange(f64),
    /// An orthotropic set that would give energy back when deformed.
    NotPositiveDefinite,
    /// The question makes sense only for an isotropic material.
    NeedsIsotropic,
    /// Values by direction without the directions of the body.
    NoFrame,
    BadFrame,
    TooFewPoints,
    /// Cycles or strains that do not rise from point to point.
    CurveNotRising,
    /// S-N curves at several stress ratios: one without a ratio, or two with
    /// the same.
    StressRatios,
    /// Creep: hotter than every test.
    HotterThanTests {
        at: f64,
        max: f64,
    },
    /// Creep tests without their temperature.
    TestTemperature,
    /// Creep: the life does not fall with the stress.
    LifeRises,
    /// Cracks: the threshold at a high load ratio is above that at zero.
    ThresholdRises,
    /// Two entries for the same partner or process.
    Twice(String),
    /// S-N: more cycles at a higher stress.
    StressRises,
    /// Stress-strain: the stress falls (necking), which is not hardening.
    StressFalls,
    /// B-H: a stronger field with no more flux.
    FluxFalls,
    /// B-H: flux without a field, or a field without flux.
    NotFromNothing,
    /// Several curves need a temperature each, rising.
    CurveTemperatures,
    /// Curves of two temperatures without a common part.
    CurvesDoNotOverlap,
    AboveCurve {
        stress: f64,
        highest: f64,
    },
    BelowCurve {
        stress: f64,
        lowest: f64,
    },
    BeyondCurve {
        strain: f64,
        last: f64,
    },
    /// Stress-strain: no point at the start of yielding.
    NoYieldPoint,
    /// Stress-strain: the elastic part is stiffer than Young's modulus.
    NotOfThisModulus,
    /// A stress ratio of 1 or more, or a frequency that is not positive.
    BadArgument(f64),
    /// Melting that ends below its start, K.
    MeltingEnds {
        start: f64,
        end: f64,
    },
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataError::NotGiven => write!(f, "not given"),
            DataError::NoName => write!(f, "the material has no name"),
            DataError::NoSource => write!(f, "marked as a standard value, but no standard is named"),
            DataError::NotANumber => write!(f, "not a finite number"),
            DataError::WrongUnit { unit, needed } => write!(
                f,
                "{} is not a unit for this value (expected one like {})",
                unit.text(),
                needed.interface_unit()
            ),
            DataError::BadTemperature(t) => write!(f, "{t} K is not a temperature"),
            DataError::EmptyTable => write!(f, "the table is empty"),
            DataError::TableLengths {
                temperatures,
                values,
            } => write!(f, "{temperatures} temperatures but {values} values"),
            DataError::TemperaturesNotRising => write!(f, "the temperatures do not rise"),
            DataError::OutsideTable { at, min, max } => {
                write!(f, "no value at {at} K, given from {min} to {max} K")
            }
            DataError::GridShape { x, y } => {
                write!(f, "not {x} rows of {y} values, one for each pair of the two variables")
            }
            DataError::GridNotRising => {
                write!(f, "the numbers along a variable do not rise from one to the next")
            }
            DataError::OutsideGrid { at, min, max } => {
                write!(f, "no value at {at}, given from {min} to {max}")
            }
            DataError::NotPositive(v) => write!(f, "{v} is not greater than zero"),
            DataError::Negative(v) => write!(f, "{v} is negative"),
            DataError::AboveOne(v) => write!(f, "{v} is more than 1"),
            DataError::NotFalling(v) => write!(f, "the exponent {v} is not below zero"),
            DataError::PartMissing(name) => write!(f, "not complete, {name} is missing"),
            DataError::UnknownPart(name) => write!(f, "this law asks for no {name}"),
            DataError::TwoLaws => write!(
                f,
                "constants of two laws are given; keep those of one and take the others out"
            ),
            DataError::StressRatios => write!(
                f,
                "each of several S-N curves needs a stress ratio of its own"
            ),
            DataError::HotterThanTests { at, max } => {
                write!(f, "no value at {at} K, the hottest test is at {max} K")
            }
            DataError::TestTemperature => write!(f, "creep tests need their temperature"),
            DataError::ThresholdRises => {
                write!(f, "the threshold does not rise with the load ratio")
            }
            DataError::LifeRises => write!(f, "the life does not fall with the stress"),
            DataError::Twice(name) => write!(f, "{name} is there twice"),
            DataError::PoissonRange(v) => {
                write!(f, "a Poisson's ratio of {v} is outside -1 to 0.5")
            }
            DataError::NotPositiveDefinite => write!(
                f,
                "the moduli and Poisson's ratios contradict each other (elasticity not positive definite)"
            ),
            DataError::NeedsIsotropic => write!(f, "only possible for an isotropic material"),
            DataError::NoFrame => write!(
                f,
                "the values depend on direction, but the body has no material directions"
            ),
            DataError::BadFrame => write!(f, "the material directions are not perpendicular"),
            DataError::TooFewPoints => write!(f, "the curve needs at least two points"),
            DataError::CurveNotRising => write!(f, "the points of the curve are not in rising order"),
            DataError::StressRises => write!(f, "the stress rises with the number of cycles"),
            DataError::StressFalls => write!(f, "the stress falls with rising strain"),
            DataError::FluxFalls => write!(f, "the flux density does not rise with the field"),
            DataError::NotFromNothing => write!(f, "the curve does not start at no field and no flux"),
            DataError::CurveTemperatures => {
                write!(f, "several curves need rising temperatures, one each")
            }
            DataError::CurvesDoNotOverlap => {
                write!(f, "the curves of neighbouring temperatures have no common part")
            }
            DataError::AboveCurve { stress, highest } => {
                write!(f, "{stress} MPa is above the curve, which starts at {highest} MPa")
            }
            DataError::BelowCurve { stress, lowest } => {
                write!(f, "{stress} MPa is below the curve, which ends at {lowest} MPa")
            }
            DataError::BeyondCurve { strain, last } => {
                write!(f, "a plastic strain of {strain} is beyond the curve, which ends at {last}")
            }
            DataError::NoYieldPoint => write!(f, "the curve has no point where yielding starts"),
            DataError::NotOfThisModulus => {
                write!(f, "the start of the curve is stiffer than Young's modulus")
            }
            DataError::BadArgument(v) => write!(f, "{v} is not possible here"),
            DataError::MeltingEnds { start, end } => {
                write!(f, "melting ends at {end} K, below its start at {start} K")
            }
        }
    }
}

impl std::error::Error for DataError {}

impl DataError {
    pub fn of(self, property: Property) -> PropertyError {
        PropertyError {
            property,
            error: self,
        }
    }
}

/// A [`DataError`] with the property it concerns.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyError {
    pub property: Property,
    pub error: DataError,
}

impl fmt::Display for PropertyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.property.label(), self.error)
    }
}

impl std::error::Error for PropertyError {}
