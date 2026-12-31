// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value of one's own: a formula over the fields of a result, such as
//! `mises(S) / Yield` (docs/design/looking-inside.md).
//!
//! It is written in the language of the parameters (`expr.rs`), with the names
//! of the fields and a few functions more. The kinds and the dimensions are
//! checked once for the whole text; then it is a list of steps for a stack
//! that runs over all points without looking up a name. There are no loops
//! and no calls of one's own, so it always ends.
//!
//! Where a point has no value (a division by zero, the root of a negative
//! number, too large a number) the result is not a number there: it is never
//! taken for 0.

mod compile;
mod powers;
mod run;

pub use powers::Powers;

use super::expr::{Dim, FormulaError};
use crate::i18n::{tr, Lang};
use run::Op;

/// The most steps of a formula.
pub const MOST_STEPS: usize = 2000;

/// What a field has at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    /// x, y, z.
    Vector,
    /// Symmetric: xx, yy, zz, yz, xz, xy.
    Tensor,
}

impl Kind {
    /// How many numbers that is.
    pub fn width(self) -> usize {
        match self {
            Kind::Number => 1,
            Kind::Vector => 3,
            Kind::Tensor => 6,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Kind::Number => "own_kind_number",
            Kind::Vector => "own_kind_vector",
            Kind::Tensor => "own_kind_tensor",
        }
    }

    /// The number of the component called `name`.
    fn part(self, name: &str) -> Option<usize> {
        let all: &[&[&str]] = match self {
            Kind::Number => &[],
            Kind::Vector => &[&["x"], &["y"], &["z"]],
            Kind::Tensor => &[
                &["xx"],
                &["yy"],
                &["zz"],
                &["yz", "zy"],
                &["xz", "zx"],
                &["xy", "yx"],
            ],
        };
        all.iter().position(|names| names.contains(&name))
    }
}

/// A field a formula may read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldName {
    /// As it is written; the case counts.
    pub name: &'static str,
    pub kind: Kind,
    pub dim: Dim,
    /// From the unit its numbers are handed over in to mm, kg, s, K.
    pub factor: f64,
}

/// Why a formula has no values.
#[derive(Clone, Debug, PartialEq)]
pub enum OwnError {
    /// The text cannot be read, or a name is not known.
    Formula(FormulaError),
    /// Two sides of `op` with other units.
    Unlike {
        op: &'static str,
        a: Powers,
        b: Powers,
    },
    /// Two sides of `op` that are not of kinds it takes.
    Kinds { op: &'static str, a: Kind, b: Kind },
    /// `func` takes a `wanted`.
    Kind {
        func: &'static str,
        wanted: Kind,
        found: Kind,
    },
    /// `func` takes a number without a unit; `angle`: an angle.
    Unit {
        func: &'static str,
        angle: bool,
        found: Powers,
    },
    /// The power of something with a unit is not a written number, or one
    /// that leaves no whole or half powers.
    Power,
    /// A point on a scale such as °C in a product.
    Scale,
    /// Which principal value: a written 1, 2 or 3.
    Which,
    /// More than [`MOST_STEPS`].
    TooMany,
    /// The formula as a whole gives no number.
    NotNumber(Kind),
    /// The wished unit cannot be read.
    BadUnit(String),
    /// The wished unit does not fit.
    UnitOff { found: Powers, unit: String },
}

impl From<FormulaError> for OwnError {
    fn from(e: FormulaError) -> OwnError {
        OwnError::Formula(e)
    }
}

impl OwnError {
    pub fn text(&self, lang: Lang) -> String {
        let fill = |key: &str, with: &[&str]| {
            let mut out = tr(lang, key).to_owned();
            for w in with {
                out = out.replacen("{}", w, 1);
            }
            out
        };
        let kind = |k: &Kind| tr(lang, k.key());
        match self {
            OwnError::Formula(e) => e.text(lang),
            OwnError::Unlike { op, a, b } => {
                fill("fx_err_mismatch", &[op, &a.text(lang), &b.text(lang)])
            }
            OwnError::Kinds { op, a, b } => fill("fx_err_mismatch", &[op, kind(a), kind(b)]),
            OwnError::Kind {
                func,
                wanted,
                found,
            } => fill("fx_err_argument", &[func, kind(wanted), kind(found)]),
            OwnError::Unit { func, angle, found } => {
                let wanted = if *angle { Dim::ANGLE } else { Dim::REAL };
                fill(
                    "fx_err_argument",
                    &[func, &wanted.text(lang), &found.text(lang)],
                )
            }
            OwnError::Power => fill("own_err_power", &[]),
            OwnError::Scale => fill("own_err_scale", &[]),
            OwnError::Which => fill("own_err_which", &[]),
            OwnError::TooMany => fill("own_err_too_many", &[&MOST_STEPS.to_string()]),
            OwnError::NotNumber(found) => fill("own_err_not_number", &[kind(found)]),
            OwnError::BadUnit(unit) => fill("own_err_bad_unit", &[unit]),
            OwnError::UnitOff { found, unit } if unit.is_empty() => {
                fill("own_err_no_unit", &[&found.text(lang)])
            }
            OwnError::UnitOff { found, unit } => {
                fill("own_err_unit_off", &[&found.text(lang), unit])
            }
        }
    }
}

/// Gives the numbers of field `.0` at point `.1`, in the unit it is handed
/// over in; what is not known there is not a number.
pub type ReadField<'a> = &'a dyn Fn(usize, usize, &mut [f64]);

/// A formula that was checked and is ready to run.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    ops: Vec<Op>,
    /// The numbers of the fields it reads, each once.
    reads: Vec<usize>,
    /// Of the wished unit: how much one of it is, and its zero.
    unit: (f64, f64),
}

impl Own {
    /// Reads and checks `text` over `fields`; its values are told in `unit`,
    /// which is empty for a number without one.
    pub fn new(text: &str, unit: &str, fields: &[FieldName]) -> Result<Own, OwnError> {
        compile::compile(text, unit, fields)
    }

    /// Which of the fields it reads, by their place in the list given.
    pub fn reads(&self) -> &[usize] {
        &self.reads
    }

    /// The value at each of `count` points; not a number where there is none.
    pub fn values(&self, count: usize, read: ReadField) -> Vec<f64> {
        let (factor, zero) = self.unit;
        let mut out = run::run(&self.ops, count, read);
        for v in &mut out {
            *v = (*v - zero) / factor;
            if !v.is_finite() {
                *v = f64::NAN;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
