// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves driven by formulas (docs/design/curve-laws.md): the
//! Knowledge **Law**, Points Repetition (on a curve, or a formula point with an
//! index parameter), Connect Curve, and the helpers Parallel Curve's law offset
//! shares with them.
//!
//! A formula of a law has one *formal parameter*, `t`, besides the document
//! parameters. It is stored as the parameter reference `User(0)` (document
//! ids start at 1), so `{u:0}` in the file. The values of the document
//! parameters a formula reads are kept beside it (refreshed by
//! [`Document::refresh_laws`] when relations are applied), so the features
//! that evaluate the formula see a changed definition exactly when a value
//! changed (the rule parameters.md §1 follows for feature numbers).

mod chain;
mod connect;
mod connect_base;
mod from_curves;
mod repetition;

pub use chain::*;
pub use connect::*;
pub use from_curves::*;
pub use repetition::*;

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::params::expr::{self, BareUnits, Expr, FormulaError};
use crate::params::{ParamId, ParamKind, ParamRef};
use crate::wireframe::{self as wf, BodyOf, Geo};
use glam::DVec3;
use kangal_kernel::bspline::{curve_derivatives, BsplineCurve};
use kangal_kernel::curve::Curve;
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The formal parameter `t` of a law.
pub const FORMAL: ParamRef = ParamRef::User(ParamId(0));

/// What the formal parameter `t` of a law is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormalKind {
    /// An angle (radians stored, degrees shown).
    #[default]
    Angle,
    /// A plain number.
    Real,
}

impl FormalKind {
    pub const ALL: [FormalKind; 2] = [FormalKind::Angle, FormalKind::Real];
    pub const LABELS: &'static [&'static str] = &["pk_angle", "pk_real"];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn param_kind(self) -> ParamKind {
        match self {
            FormalKind::Angle => ParamKind::Angle,
            FormalKind::Real => ParamKind::Real,
        }
    }
}

/// The value a formula reads of one document parameter, as last seen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LawValue {
    pub param: ParamRef,
    pub value: f64,
    pub kind: ParamKind,
}

/// One formula with the formal parameter `t`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LawExpr {
    /// The stored form: references by id (`{u:1} * cos({u:0})`).
    pub formula: String,
    /// The values of the document parameters it reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<LawValue>,
}

impl Default for LawExpr {
    fn default() -> LawExpr {
        LawExpr {
            formula: "0".into(),
            values: Vec::new(),
        }
    }
}

fn parse_stored(formula: &str) -> Result<Expr, FormulaError> {
    expr::parse(formula, &|_| None)
}

impl LawExpr {
    /// The formula as typed (names, `t` the formal parameter), with the
    /// values of what it reads now.
    pub fn parse(doc: &Document, text: &str) -> Result<LawExpr, FormulaError> {
        let e = expr::parse(text, &|name| {
            if name == "t" {
                Some(FORMAL)
            } else {
                doc.resolve_param(name)
            }
        })?;
        let mut out = LawExpr {
            formula: e.print(&expr::stored_ref),
            values: Vec::new(),
        };
        out.refresh(doc)?;
        Ok(out)
    }

    /// The formula as shown.
    pub fn shown(&self, doc: &Document) -> String {
        match parse_stored(&self.formula) {
            Ok(e) => e.print(&|r| {
                if *r == FORMAL {
                    "t".into()
                } else {
                    doc.param_name(r)
                }
            }),
            Err(_) => self.formula.clone(),
        }
    }

    /// Reads the values again. A parameter that is gone keeps its last
    /// value and is the error.
    pub fn refresh(&mut self, doc: &Document) -> Result<(), FormulaError> {
        let refs = parse_stored(&self.formula)?.refs();
        let mut values = Vec::new();
        let mut missing = None;
        for r in refs.into_iter().filter(|r| *r != FORMAL) {
            match doc.param_value(&r).filter(|_| !doc.follows_cost(&r)) {
                Some((value, kind)) => values.push(LawValue {
                    param: r,
                    value,
                    kind,
                }),
                None => {
                    missing.get_or_insert_with(|| unreadable(doc, &r));
                    values.extend(self.values.iter().find(|v| v.param == r).cloned());
                }
            }
        }
        self.values = values;
        missing.map_or(Ok(()), Err)
    }

    /// The first parameter the formula reads that is gone.
    pub fn broken(&self, doc: &Document) -> Option<FormulaError> {
        let refs = parse_stored(&self.formula).ok()?.refs();
        refs.iter()
            .filter(|r| **r != FORMAL)
            .find(|r| doc.param_value(r).is_none() || doc.follows_cost(r))
            .map(|r| unreadable(doc, r))
    }

    /// Parsed once, to evaluate at many `t`.
    pub fn compile(&self, formal: FormalKind, out: ParamKind) -> Result<Compiled, FormulaError> {
        Ok(Compiled {
            e: parse_stored(&self.formula)?,
            values: self.values.clone(),
            formal,
            out,
        })
    }
}

/// Why a law cannot read `r`: it is gone, or a cost, which the shape a law
/// gives leads to.
fn unreadable(doc: &Document, r: &ParamRef) -> FormulaError {
    let name = doc.param_label(r);
    match doc.param_value(r) {
        Some(_) => FormulaError::AfterShape(name),
        None => FormulaError::Missing(name),
    }
}

/// A [`LawExpr`] ready to evaluate.
pub struct Compiled {
    e: Expr,
    values: Vec<LawValue>,
    formal: FormalKind,
    out: ParamKind,
}

impl Compiled {
    pub fn at(&self, t: f64) -> Result<f64, FormulaError> {
        let value = |r: &ParamRef| -> Result<(f64, ParamKind), FormulaError> {
            if *r == FORMAL {
                return Ok((t, self.formal.param_kind()));
            }
            self.values
                .iter()
                .find(|v| v.param == *r)
                .map(|v| (v.value, v.kind))
                .ok_or_else(|| FormulaError::Missing(expr::stored_ref(r)))
        };
        let q = expr::eval(&self.e, &value, BareUnits::FORMULA)?;
        expr::assign(q, self.out, BareUnits::FORMULA)
    }
}

/// A law ready to call over `0..1` of its range.
pub type FormulaFn = Box<dyn Fn(f64) -> Result<f64, FormulaError> + Send + Sync>;

/// Knowledge Law: a formula of `t`, or the distance between two
/// curves, that other features call.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Law {
    pub formal: FormalKind,
    /// What the law gives: a length, an angle or a real.
    pub output: ParamKind,
    pub body: LawExpr,
    /// The law is read from two curves, not from the formula (the Law of
    /// Surface Design).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<LawCurves>,
}

impl Law {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.curves.iter().flat_map(LawCurves::references)
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.curves.iter_mut().flat_map(LawCurves::references_mut)
    }

    /// The law ready to call, over `0..1` of its range.
    pub fn follow(
        &self,
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
    ) -> Result<FormulaFn, Failure> {
        match &self.curves {
            Some(c) => c.follow(doc, built, body_of, self.output),
            None => self.compile().map_err(formula_failed),
        }
    }

    /// The law at `x` in `0..1` of its range: `x` itself for a Real formal
    /// parameter, a full turn for an angle.
    pub fn compile(&self) -> Result<FormulaFn, FormulaError> {
        let c = self.body.compile(self.formal, self.output)?;
        let span = match self.formal {
            FormalKind::Angle => TAU,
            FormalKind::Real => 1.0,
        };
        Ok(Box::new(move |x: f64| c.at(x * span)))
    }
}

pub(crate) fn formula_failed(e: FormulaError) -> Failure {
    Failure {
        key: "err_formula",
        detail: Some(Detail::raw(e.text(crate::i18n::Lang::En))),
    }
}

/// The result of a feature of this module (a repetition or a connect).
pub fn build(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    match kind {
        FeatureKind::PointRepetition(x) => repetition(doc, built, x, feature, body_of),
        FeatureKind::ConnectCurve(x) => connect(doc, built, x, feature, body_of),
        _ => Err("err_gsd_missing".into()),
    }
}

/// The formulas a feature holds with the formal parameter.
pub fn exprs(kind: &FeatureKind) -> Vec<&LawExpr> {
    match kind {
        FeatureKind::Law(x) if x.curves.is_none() => vec![&x.body],
        FeatureKind::PointRepetition(x) if x.mode == RepetitionMode::Formula => {
            vec![&x.x, &x.y, &x.z]
        }
        _ => Vec::new(),
    }
}

impl Document {
    /// Reads the parameter values of every law and formula point again
    /// (part of applying the relations, parameters.md §5).
    pub fn refresh_laws(&mut self) {
        let ids: Vec<FeatureId> = self
            .state
            .features
            .iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    FeatureKind::Law(_) | FeatureKind::PointRepetition(_)
                )
            })
            .map(|f| f.id)
            .collect();
        for id in ids {
            let Some(mut kind) = self.feature(id).map(|f| f.kind.clone()) else {
                continue;
            };
            match &mut kind {
                FeatureKind::Law(x) => {
                    let _ = x.body.refresh(self);
                }
                FeatureKind::PointRepetition(x) => {
                    for e in [&mut x.x, &mut x.y, &mut x.z] {
                        let _ = e.refresh(self);
                    }
                }
                _ => {}
            }
            if self.feature(id).is_some_and(|f| f.kind != kind) {
                if let Some(f) = self.feature_mut(id) {
                    f.kind = kind;
                }
            }
        }
    }

    /// Features whose law formulas read a parameter that is gone.
    pub(crate) fn law_failures(&self) -> Vec<(FeatureId, FormulaError)> {
        self.state
            .features
            .iter()
            .filter_map(|f| {
                exprs(&f.kind)
                    .into_iter()
                    .find_map(|e| e.broken(self))
                    .map(|e| (f.id, e))
            })
            .collect()
    }
}
