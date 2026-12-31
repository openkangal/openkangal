// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a parameter study knows of its inputs beside their values
//! (docs/design/parameter-study.md): how each scatters from part to part,
//! what must hold between them, and what was measured on real parts.

use super::formula::fitted;
use super::{Analysis, Formula, ParameterStudy, Reads, Varied, VariedValues};
use crate::params::expr::FormulaError;
use crate::params::{ParamKind, ParamRef};
use serde::{Deserialize, Serialize};

/// How an input scatters around the value a design has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InputScatter {
    /// As the [`Varied`] has them.
    pub document: String,
    pub parameter: ParamRef,
    pub kind: ScatterKind,
    /// In the unit of the input: to each side of [`ScatterKind::Even`], one
    /// spread of the others; of [`ScatterKind::WeakestLink`] its shape.
    pub wide: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScatterKind {
    /// Any value so far to each side is as likely as any other.
    Even,
    /// Most parts near the value, few far off.
    Normal,
    /// Never below 0, with a longer upper end.
    Skewed,
    /// The weakest of many places decides: 63 of 100 parts lie below the
    /// value.
    WeakestLink,
}

/// What must hold between inputs: one side is not more than the other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub less: Formula,
    pub more: Formula,
}

/// Values measured on real parts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    /// What each column has: an input that was known, or a result.
    pub columns: Vec<Reads>,
    pub rows: Vec<MeasuredRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeasuredRow {
    /// In the unit each is held in; none: not measured there.
    pub values: Vec<Option<f64>>,
    /// How much it counts beside the others.
    pub weight: f64,
}

impl ScatterKind {
    /// In the order the dialog offers them.
    pub const ALL: [ScatterKind; 4] = [
        ScatterKind::Even,
        ScatterKind::Normal,
        ScatterKind::Skewed,
        ScatterKind::WeakestLink,
    ];
}

impl InputScatter {
    pub fn is_of(&self, v: &Varied) -> bool {
        self.document == v.document && self.parameter == v.parameter
    }
}

impl Measurement {
    fn is_usable(&self) -> bool {
        let sound = |r: &MeasuredRow| {
            r.values.len() == self.columns.len()
                && r.values.iter().flatten().all(|v| v.is_finite())
                && r.weight.is_finite()
                && r.weight >= 0.0
        };
        self.rows.iter().all(sound)
    }
}

impl Varied {
    /// Only a number that is given can scatter: no material, no count and
    /// nothing that follows from others.
    pub fn can_scatter(&self) -> bool {
        let is_given = !matches!(
            self.values,
            VariedValues::Materials(_) | VariedValues::Formula(_)
        );
        is_given && self.kind != ParamKind::Integer
    }
}

impl ParameterStudy {
    pub fn scatter_of(&self, v: &Varied) -> Option<&InputScatter> {
        let own = self.scatter.iter().find(|s| s.is_of(v));
        own.filter(|_| v.can_scatter())
    }

    /// `v` scatters so from now on; none: it does not.
    pub fn set_scatter(&mut self, v: &Varied, scatter: Option<(ScatterKind, f64)>) {
        self.scatter.retain(|s| !s.is_of(v));
        self.scatter
            .extend(scatter.map(|(kind, wide)| InputScatter {
                document: v.document.clone(),
                parameter: v.parameter.clone(),
                kind,
                wide,
            }));
    }

    /// What is said of inputs that are no longer varied goes.
    pub fn forget_lost_inputs(&mut self) {
        let varied = std::mem::take(&mut self.varied);
        let is_there = |r: &Reads| match r {
            Reads::Input {
                document,
                parameter,
            } => (varied.iter()).any(|v| v.document == *document && v.parameter == *parameter),
            Reads::Result(_) => true,
        };
        self.scatter.retain(|s| varied.iter().any(|v| s.is_of(v)));
        self.relations
            .retain(|r| r.less.reads.iter().chain(&r.more.reads).all(is_there));
        if let Some(m) = &self.measured {
            if !m.columns.iter().all(is_there) {
                self.measured = None;
            }
        }
        self.varied = varied;
    }

    /// Does the design with the values `row` keep every relation?
    pub fn keeps_relations(&self, a: &Analysis, row: &[f64]) -> Result<bool, FormulaError> {
        let value = |r: &Reads| {
            let Reads::Input {
                document,
                parameter,
            } = r
            else {
                return None;
            };
            let same = |v: &Varied| v.document == *document && v.parameter == *parameter;
            let at = self.varied.iter().position(same)?;
            Some((*row.get(at)?, a.quantity_of(&self.varied[at])))
        };
        for r in &self.relations {
            let (less, more) = (r.less.value(&value)?, r.more.value(&value)?);
            let (less, more) = fitted(less, more)?;
            // A hair over is rounding.
            if less > more + 1e-9 * more.abs() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn is_sound_beside(&self) -> bool {
        let scatter = |s: &InputScatter| s.wide.is_finite() && s.wide > 0.0;
        self.scatter.iter().all(scatter)
            && (self.relations.iter()).all(|r| r.less.is_usable() && r.more.is_usable())
            && self.measured.as_ref().is_none_or(Measurement::is_usable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::ParamId;

    fn length(id: u64, values: &[f64]) -> Varied {
        Varied {
            document: "part".into(),
            parameter: ParamRef::User(ParamId(id)),
            name: format!("Length.{id}"),
            kind: ParamKind::Length,
            values: VariedValues::List(values.to_vec()),
        }
    }

    fn formula(text: &str) -> Formula {
        let find = |name: &str| {
            let id = name.strip_prefix('L')?.parse().ok()?;
            Some(Reads::Input {
                document: "part".into(),
                parameter: ParamRef::User(ParamId(id)),
            })
        };
        Formula::read(text, &find).unwrap()
    }

    #[test]
    fn designs_that_break_a_relation_are_left_out() {
        let mut study = ParameterStudy {
            varied: vec![length(1, &[2.0, 4.0]), length(2, &[3.0, 5.0])],
            relations: vec![Relation {
                less: formula("L1 + 1 mm"),
                more: formula("L2"),
            }],
            ..ParameterStudy::default()
        };
        let a = Analysis::new();
        let rows = [[2.0, 3.0], [2.0, 5.0], [4.0, 5.0]];
        assert_eq!(study.wanted(&a).unwrap(), rows);
        assert_eq!(study.left_out(&a), 1);
        // A number without a unit is one of mm beside a length.
        study.relations[0].less = formula("4");
        assert_eq!(study.wanted(&a).unwrap(), [[2.0, 5.0], [4.0, 5.0]]);
        study.relations[0].less = formula("4 kg");
        assert!(study.wanted(&a).is_err());
        // The input is gone, and what was said of it.
        let gone = study.varied[1].clone();
        study.set_scatter(&gone, Some((ScatterKind::Normal, 0.1)));
        assert!(study.scatter_of(&gone).is_some());
        study.varied.pop();
        study.forget_lost_inputs();
        assert!(study.relations.is_empty() && study.scatter.is_empty());
        assert_eq!(study.varied.len(), 1);
    }
}
