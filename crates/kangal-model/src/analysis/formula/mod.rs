// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas of a parameter study (docs/design/parameter-study.md,
//! "Formulas"): a value of one input that follows from others, and a result
//! worked out from other numbers. They are written in the formula language of
//! the parameters, with units. What a formula reads stands beside its text,
//! which names each by its place there (`{u:0}`): a rename breaks nothing.

use super::DesignResult;
use crate::params::expr::{
    eval_quantities, is_plain_name, parse, stored_ref, BareUnits, Dim, FormulaError,
    Quantity as Value,
};
use crate::params::{ParamId, ParamKind, ParamRef};
use crate::units::Quantity;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Formula {
    /// In the stored form of the language: `{u:0} * 2`.
    pub text: String,
    /// What the numbers in `text` stand for, by their places.
    pub reads: Vec<Reads>,
}

/// Something a formula reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reads {
    /// The value of an input of the study (`Varied`).
    Input {
        document: String,
        parameter: ParamRef,
    },
    Result(DesignResult),
}

/// A result of a study that is worked out from others.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultFormula {
    /// Of `DesignResult::Formula`; it never changes.
    pub id: u32,
    pub name: String,
    pub formula: Formula,
}

/// The quantities a value of a formula may turn out to be, the usual one of
/// each dimension.
const KNOWN: [Quantity; 22] = [
    Quantity::Length,
    Quantity::Angle,
    Quantity::Area,
    Quantity::Volume,
    Quantity::Mass,
    Quantity::Density,
    Quantity::Inertia,
    Quantity::Force,
    Quantity::Moment,
    Quantity::Pressure,
    Quantity::Temperature,
    Quantity::Time,
    Quantity::Frequency,
    Quantity::Velocity,
    Quantity::Acceleration,
    Quantity::AngularVelocity,
    Quantity::Stiffness,
    Quantity::Power,
    Quantity::HeatFlux,
    Quantity::HeatTransfer,
    Quantity::Voltage,
    Quantity::Current,
];

/// `v` as one of the quantities of the program. One of a dimension the
/// program has no unit for stays a number in mm, kg and s.
pub(super) fn known(v: Value) -> (f64, Quantity) {
    if v.dim == Dim::REAL {
        return (v.v, Quantity::Real);
    }
    let own = KNOWN.into_iter().find(|q| q.dim().0 == v.dim);
    own.map_or((v.v, Quantity::Real), |q| (v.v / q.dim().1, q))
}

/// `v` for an input of `kind` that measures `quantity`.
pub(super) fn assigned(v: Value, kind: ParamKind, quantity: Quantity) -> Result<f64, FormulaError> {
    let (dim, factor) = quantity.dim();
    let v = BareUnits::FORMULA.fit(v, dim);
    if v.dim != dim {
        return Err(FormulaError::Result {
            expected: dim,
            found: v.dim,
        });
    }
    let out = v.v / factor;
    match kind {
        ParamKind::Integer if (out - out.round()).abs() > 1e-9 => {
            Err(FormulaError::NotInteger(out))
        }
        ParamKind::Integer => Ok(out.round()),
        _ => Ok(out),
    }
}

/// Two values as numbers that can be compared; a number without a unit takes
/// that of the other.
pub(super) fn fitted(a: Value, b: Value) -> Result<(f64, f64), FormulaError> {
    let (a, b) = (
        BareUnits::FORMULA.fit(a, b.dim),
        BareUnits::FORMULA.fit(b, a.dim),
    );
    match a.dim == b.dim {
        true => Ok((a.v, b.v)),
        false => Err(FormulaError::Result {
            expected: a.dim,
            found: b.dim,
        }),
    }
}

impl Formula {
    /// `text` as it was typed; `find` knows what a name stands for.
    pub fn read(text: &str, find: &dyn Fn(&str) -> Option<Reads>) -> Result<Formula, FormulaError> {
        let reads: RefCell<Vec<Reads>> = RefCell::default();
        let expr = parse(text, &|name| {
            let own = find(name)?;
            let mut all = reads.borrow_mut();
            let at = all.iter().position(|r| *r == own).unwrap_or(all.len());
            if at == all.len() {
                all.push(own);
            }
            Some(ParamRef::User(ParamId(at as u64)))
        })?;
        Ok(Formula {
            text: expr.print(&stored_ref),
            reads: reads.into_inner(),
        })
    }

    fn at(&self, r: &ParamRef) -> Option<&Reads> {
        match r {
            ParamRef::User(id) => self.reads.get(usize::try_from(id.0).ok()?),
            ParamRef::Feature { .. } => None,
        }
    }

    /// As it is typed, with the names `name` gives.
    pub fn shown(&self, name: &dyn Fn(&Reads) -> String) -> String {
        let Ok(expr) = parse(&self.text, &|_| None) else {
            return self.text.clone();
        };
        expr.print(&|r| {
            let own = self.at(r).map_or_else(|| "?".to_owned(), name);
            match is_plain_name(&own) {
                true => own,
                false => format!("`{own}`"),
            }
        })
    }

    /// What it gives with the values of `value`, each in the unit its
    /// quantity is held in.
    pub fn value(
        &self,
        value: &dyn Fn(&Reads) -> Option<(f64, Quantity)>,
    ) -> Result<Value, FormulaError> {
        let expr = parse(&self.text, &|_| None)?;
        let of = |r: &ParamRef| {
            let own = self.at(r).and_then(value);
            let (v, q) = own.ok_or_else(|| FormulaError::Missing(stored_ref(r)))?;
            let (dim, factor) = q.dim();
            Ok(Value {
                v: v * factor,
                dim,
                bare: false,
            })
        };
        eval_quantities(&expr, &of, BareUnits::FORMULA)
    }

    pub(super) fn is_usable(&self) -> bool {
        parse(&self.text, &|_| None).is_ok_and(|e| e.refs().iter().all(|r| self.at(r).is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(name: &str) -> Option<Reads> {
        match name {
            "mass" => Some(Reads::Result(DesignResult::Mass)),
            "largest stress" => Some(Reads::Result(DesignResult::VonMises)),
            _ => None,
        }
    }

    fn names(r: &Reads) -> String {
        match r {
            Reads::Result(DesignResult::Mass) => "mass".into(),
            _ => "largest stress".into(),
        }
    }

    fn values(r: &Reads) -> Option<(f64, Quantity)> {
        match r {
            Reads::Result(DesignResult::Mass) => Some((2.0, Quantity::Mass)),
            Reads::Result(DesignResult::VonMises) => Some((50.0, Quantity::Pressure)),
            _ => None,
        }
    }

    #[test]
    fn a_formula_reads_as_it_was_typed_and_keeps_its_units() {
        let f = Formula::read("200 MPa / `largest stress` + mass / 1 kg", &find).unwrap();
        assert_eq!(f.reads.len(), 2);
        assert!(f.shown(&names).contains("`largest stress`"));
        let again = Formula::read(&f.shown(&names), &find).unwrap();
        assert_eq!(again, f);
        let (v, q) = known(f.value(&values).unwrap());
        assert!((v - 6.0).abs() < 1e-9 && q == Quantity::Real, "{v} {q:?}");
        // A stress times an area is a force.
        let f = Formula::read("`largest stress` * 3 mm * 4 mm", &find).unwrap();
        let (v, q) = known(f.value(&values).unwrap());
        assert!(
            (v - 600.0).abs() < 1e-6 && q == Quantity::Force,
            "{v} {q:?}"
        );
    }

    #[test]
    fn units_that_do_not_fit_are_refused() {
        let f = Formula::read("mass + `largest stress`", &find).unwrap();
        assert!(f.value(&values).is_err());
        assert!(Formula::read("width * 2", &find).is_err());
        let f = Formula::read("mass * 2", &find).unwrap();
        let v = f.value(&values).unwrap();
        assert!(assigned(v, ParamKind::Length, Quantity::Length).is_err());
        let half = Formula::read("7 / 2", &find).unwrap();
        let v = half.value(&values).unwrap();
        assert!(assigned(v, ParamKind::Integer, Quantity::Real).is_err());
        assert_eq!(assigned(v, ParamKind::Length, Quantity::Length), Ok(3.5));
    }
}
