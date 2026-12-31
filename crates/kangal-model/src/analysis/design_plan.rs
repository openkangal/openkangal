// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plans of designs in a parameter study (docs/design/parameter-study.md,
//! "Plans"): which designs of the ranges are computed, laid by
//! `kangal_optimize::plans`.

use super::kept::is_usual;
use super::{ParameterStudy, Varied, VariedValues};
use crate::params::expr::FormulaError;
use crate::params::ParamKind;
use kangal_optimize::plans::{Input, Kind, Laid, Plan, PlanError};
use serde::{Deserialize, Serialize};

/// Which designs are computed, in the place of every value with every other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignPlan {
    pub kind: PlanKind,
    /// How many designs: of an even cover, and at least of a part of the
    /// corners.
    pub runs: u32,
    /// Another one gives another even cover.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub seed: u32,
    /// The middle of the ranges as one more design.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub middle: bool,
}

/// As the kinds of `kangal_optimize::plans`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanKind {
    #[default]
    Star,
    Corners,
    PartCorners,
    CornersStar,
    EdgeMiddles,
    Even,
}

/// Why a study has no designs.
#[derive(Clone, Debug, PartialEq)]
pub enum NoDesigns {
    Formula(FormulaError),
    Plan(PlanError),
}

impl From<FormulaError> for NoDesigns {
    fn from(e: FormulaError) -> NoDesigns {
        NoDesigns::Formula(e)
    }
}

impl PlanKind {
    /// In the order of `kangal_optimize::plans::Kind`.
    pub const ALL: [PlanKind; 6] = [
        PlanKind::Star,
        PlanKind::Corners,
        PlanKind::PartCorners,
        PlanKind::CornersStar,
        PlanKind::EdgeMiddles,
        PlanKind::Even,
    ];

    /// Does the person say how many designs there are?
    pub fn asks_runs(self) -> bool {
        matches!(self, PlanKind::PartCorners | PlanKind::Even)
    }

    /// Is the middle a design only when it is asked for?
    pub fn asks_middle(self) -> bool {
        !matches!(self, PlanKind::Star | PlanKind::CornersStar)
    }

    fn laid_as(self) -> Kind {
        match self {
            PlanKind::Star => Kind::Star,
            PlanKind::Corners => Kind::Corners,
            PlanKind::PartCorners => Kind::PartCorners,
            PlanKind::CornersStar => Kind::CornersStar,
            PlanKind::EdgeMiddles => Kind::EdgeMiddles,
            PlanKind::Even => Kind::Even,
        }
    }
}

impl DesignPlan {
    /// A plan of `kind` as it is proposed for `inputs` inputs: an even cover
    /// has enough designs for a square law of up to four inputs, and to
    /// leave some out.
    pub fn proposed(kind: PlanKind, inputs: usize) -> DesignPlan {
        DesignPlan {
            kind,
            runs: match kind {
                PlanKind::Even => (5 * inputs as u32).max(10),
                _ => 8,
            },
            seed: 0,
            middle: kind.asks_middle() && kind != PlanKind::Even,
        }
    }
}

impl Varied {
    /// What a plan takes it for; none: it follows from others.
    fn planned_as(&self) -> Option<Input> {
        match &self.values {
            VariedValues::Formula(_) => None,
            VariedValues::Materials(all) => Some(Input::Choice(all.len())),
            _ => Some(Input::Range),
        }
    }

    /// Its value at `place` of a plan: a part of its range, or the number of
    /// a material. A list has only its own values: the place is that in the
    /// rising list.
    fn at_place(&self, place: f64) -> Option<f64> {
        let value = match &self.values {
            VariedValues::Range { from, to, .. } => from + place * (to - from),
            VariedValues::Materials(_) => place,
            VariedValues::List(_) => {
                let mut own = self.values.all(self.kind);
                own.sort_by(f64::total_cmp);
                let at = (place * own.len() as f64) as usize;
                *own.get(at.min(own.len().saturating_sub(1)))?
            }
            VariedValues::Formula(_) => return None,
        };
        Some(match self.kind {
            ParamKind::Integer => value.round(),
            _ => value,
        })
    }
}

impl ParameterStudy {
    /// The runs of its plan, for the inputs that do not follow from others;
    /// none: it has no plan.
    pub fn laid(&self) -> Option<Result<Laid, PlanError>> {
        let plan = self.plan?;
        let own = Plan {
            kind: plan.kind.laid_as(),
            runs: plan.runs as usize,
            seed: plan.seed.into(),
            middle: plan.middle && plan.kind.asks_middle(),
        };
        let inputs: Vec<Input> = self.varied.iter().filter_map(Varied::planned_as).collect();
        Some(own.laid(&inputs, Self::MOST_DESIGNS))
    }

    /// The values of the designs of a plan; what a formula gives is 0 yet.
    pub(super) fn planned_rows(&self, laid: &Laid) -> Vec<Vec<f64>> {
        let is_empty = |v: &Varied| match &v.values {
            VariedValues::List(all) => all.is_empty(),
            VariedValues::Materials(all) => all.is_empty(),
            _ => false,
        };
        if self.varied.iter().any(is_empty) {
            return Vec::new();
        }
        let row = |run: &Vec<f64>| {
            let mut places = run.iter();
            let one = |v: &Varied| {
                let place = v.planned_as().and_then(|_| places.next());
                place.and_then(|p| v.at_place(*p)).unwrap_or(0.0)
            };
            self.varied.iter().map(one).collect()
        };
        laid.runs.iter().map(row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Analysis, Formula, Reads};
    use super::*;
    use crate::params::{ParamId, ParamRef};

    fn varied(n: u64, kind: ParamKind, values: VariedValues) -> Varied {
        Varied {
            document: "part".into(),
            parameter: ParamRef::User(ParamId(n)),
            name: format!("Length.{n}"),
            kind,
            values,
        }
    }

    fn range(from: f64, to: f64) -> VariedValues {
        VariedValues::Range { from, to, count: 5 }
    }

    #[test]
    fn a_plan_takes_the_place_of_every_value() {
        let a = Analysis::new();
        let first = varied(1, ParamKind::Length, range(2.0, 4.0));
        let read = Reads::Input {
            document: "part".into(),
            parameter: first.parameter.clone(),
        };
        let find = |name: &str| (name == "D").then(|| read.clone());
        let follows = VariedValues::Formula(Formula::read("D * 2", &find).unwrap());
        let list = VariedValues::List(vec![7.0, 1.0, 5.0]);
        let mut study = ParameterStudy {
            varied: vec![
                first,
                varied(2, ParamKind::Length, follows),
                varied(3, ParamKind::Integer, list),
            ],
            plan: Some(DesignPlan {
                kind: PlanKind::Corners,
                runs: 8,
                seed: 0,
                middle: true,
            }),
            ..ParameterStudy::default()
        };
        let known = [
            [2.0, 4.0, 1.0],
            [4.0, 8.0, 1.0],
            [2.0, 4.0, 7.0],
            [4.0, 8.0, 7.0],
            [3.0, 6.0, 5.0],
        ];
        assert_eq!(study.wanted(&a).unwrap(), known);
        study.plan = Some(DesignPlan::proposed(PlanKind::EdgeMiddles, 2));
        let refused = Err(NoDesigns::Plan(PlanError::EdgesFor));
        assert_eq!(study.wanted(&a), refused);
        study.plan = Some(DesignPlan::proposed(PlanKind::Even, 2));
        assert_eq!(study.wanted(&a).unwrap().len(), 10);
    }
}
