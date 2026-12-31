// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results of the designs of a parameter study (docs/design/
//! parameter-study.md, "Results"): every number each study gives, kept for
//! every design; the limits they are held against and the order of the
//! designs. A kind of study made later has its numbers here without more:
//! they are those of `gives.rs`.

use super::formula::known;
use super::parameter_study::{CaseNumbers, DesignOutcome, DesignRow, ParameterStudy};
use super::{Analysis, ItemId, Reads, Shown, Study, StudyKind, VON_MISES_AWAY};
use crate::units::Quantity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A number of a design that is compared.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DesignResult {
    #[default]
    VonMises,
    Displacement,
    Safety,
    /// The first natural frequency.
    Frequency,
    /// The smallest load factor at which the part buckles.
    LoadFactor,
    Mass,
    /// Any number of one study.
    Number(StudyNumber),
    /// One that is worked out from others, by the id of its formula.
    Formula(u32),
}

/// A number of a study, or one of a list.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StudyNumber {
    pub study: ItemId,
    /// As [`StudyNumbers`] has it.
    pub id: String,
    /// The place in a list, from 0.
    #[serde(default, skip_serializing_if = "is_first")]
    pub place: u32,
}

fn is_first(place: &u32) -> bool {
    *place == 0
}

/// The numbers one study gave for a design.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyNumbers {
    pub study: ItemId,
    /// By the ids of what the kind gives and those of [`StudyNumber`], in
    /// the unit each is held in.
    pub numbers: BTreeMap<String, Vec<f64>>,
}

/// Which side of a limit is good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LimitSide {
    AtMost,
    AtLeast,
}

/// A limit of a result; the value of a parameter at which it is reached is
/// looked for within the values of that parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub result: DesignResult,
    /// In the unit the result is held in.
    pub limit: f64,
    /// Absent: the usual side of the result ([`DesignResult::is_least`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<LimitSide>,
}

/// A result that says which design is better.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wish {
    pub result: DesignResult,
    /// Is more of it better?
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub largest: bool,
    /// How much it counts beside the others.
    pub weight: f64,
}

/// A number a study gives, before it is computed.
pub struct NumberOffered {
    pub id: String,
    /// The text key of its name.
    pub name: &'static str,
    /// The text key of which of a long list it is; empty: itself.
    pub of_list: &'static str,
    pub quantity: Quantity,
}

/// So many of a list are kept one by one; of a longer one also the largest,
/// the smallest and the last.
const LONGEST: usize = 12;
/// These, after the id of the list.
const OF_LIST: [(&str, &str); 3] = [
    (".largest", "ana_of_list_largest"),
    (".least", "ana_of_list_least"),
    (".last", "ana_of_list_last"),
];

impl StudyNumber {
    /// Ids of what is worked out beside the numbers of a kind.
    pub const SAFETY: &'static str = "safety";
    pub const SAFETY_AWAY: &'static str = "safety_away";
    pub const MASS: &'static str = "mass";
}

impl DesignResult {
    /// Those that are of all studies together: the one that decides counts.
    pub const ALL: [DesignResult; 6] = [
        DesignResult::VonMises,
        DesignResult::Displacement,
        DesignResult::Safety,
        DesignResult::Frequency,
        DesignResult::LoadFactor,
        DesignResult::Mass,
    ];

    /// Is more of it usually better, so that a limit is the least it may be?
    pub fn is_least(&self) -> bool {
        match self {
            DesignResult::Safety | DesignResult::Frequency | DesignResult::LoadFactor => true,
            DesignResult::Number(n) => matches!(
                n.id.as_str(),
                StudyNumber::SAFETY
                    | StudyNumber::SAFETY_AWAY
                    | "fatigue_safety"
                    | "life"
                    | "load_factor"
                    | "load_factors"
                    | "frequencies"
                    | "critical_speed"
            ),
            _ => false,
        }
    }
}

impl Goal {
    pub fn is_least(&self) -> bool {
        match self.side {
            Some(side) => side == LimitSide::AtLeast,
            None => self.result.is_least(),
        }
    }

    /// Is `value` on the good side of it?
    pub fn is_kept(&self, value: f64) -> bool {
        match self.is_least() {
            true => value >= self.limit,
            false => value <= self.limit,
        }
    }
}

impl StudyNumbers {
    /// What `study`, solved, gives, with `beside` worked out from outside.
    pub fn of(study: &Study, beside: &[(&str, Option<f64>)]) -> StudyNumbers {
        let mut numbers: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for g in study.kind.about().gives.numbers {
            let Some(mut all) = study.number(g.id) else {
                continue;
            };
            if all.len() > LONGEST {
                let ends = [
                    all.iter().copied().reduce(f64::max),
                    all.iter().copied().reduce(f64::min),
                    all.last().copied(),
                ];
                for ((end, _), v) in OF_LIST.iter().zip(ends) {
                    numbers.insert(format!("{}{end}", g.id), v.into_iter().collect());
                }
                all.truncate(LONGEST);
            }
            numbers.insert(g.id.to_owned(), all);
        }
        for (id, v) in beside {
            if let Some(v) = v {
                numbers.entry((*id).to_owned()).or_insert_with(|| vec![*v]);
            }
        }
        // A file has no number for one without end.
        numbers.retain(|_, all| !all.is_empty() && all.iter().all(|v| v.is_finite()));
        StudyNumbers {
            study: study.id,
            numbers,
        }
    }
}

impl StudyKind {
    /// Every number a study of this kind gives a design, lists by their ends
    /// and as themselves.
    pub fn numbers_of_design(self) -> Vec<NumberOffered> {
        let gives = self.about().gives;
        let mut out: Vec<NumberOffered> = Vec::new();
        for g in gives.numbers {
            let mut add = |id: String, of_list: &'static str| {
                out.push(NumberOffered {
                    id,
                    name: g.name,
                    of_list,
                    quantity: g.quantity,
                });
            };
            add(g.id.to_owned(), "");
            if g.several {
                let ends = OF_LIST.iter();
                ends.for_each(|(end, key)| add(format!("{}{end}", g.id), *key));
            }
        }
        let is_strong = gives.fields.contains(&Shown::VonMises);
        let more = [
            (StudyNumber::SAFETY, "ana_safety", Quantity::Real, is_strong),
            (
                VON_MISES_AWAY,
                "ana_max_von_mises_away",
                Quantity::Pressure,
                self.has_peaks(),
            ),
            (
                StudyNumber::SAFETY_AWAY,
                "ana_safety_away",
                Quantity::Real,
                self.has_peaks(),
            ),
            (StudyNumber::MASS, "ana_mass", Quantity::Mass, true),
        ];
        for (id, name, quantity, _) in more.into_iter().filter(|m| m.3) {
            if out.iter().all(|o| o.id != id) {
                out.push(NumberOffered {
                    id: id.to_owned(),
                    name,
                    of_list: "",
                    quantity,
                });
            }
        }
        out
    }
}

impl CaseNumbers {
    pub fn of(&self, result: &DesignResult) -> Option<f64> {
        match result {
            DesignResult::VonMises => self.von_mises,
            DesignResult::Displacement => self.displacement,
            DesignResult::Safety => self.safety,
            DesignResult::Frequency => self.frequency,
            DesignResult::LoadFactor => self.load_factor,
            DesignResult::Mass | DesignResult::Number(_) | DesignResult::Formula(_) => None,
        }
    }
}

impl DesignOutcome {
    /// Its value of `result`: over all cases the one that decides, so the
    /// largest stress and the smallest safety factor. That of a formula:
    /// [`Analysis::result_of`].
    pub fn worst(&self, result: &DesignResult) -> Option<f64> {
        let DesignOutcome::Solved {
            mass,
            cases,
            numbers,
        } = self
        else {
            return None;
        };
        match result {
            DesignResult::Mass => return *mass,
            DesignResult::Number(n) => {
                let own = numbers.iter().find(|s| s.study == n.study)?;
                return own.numbers.get(&n.id)?.get(n.place as usize).copied();
            }
            _ => {}
        }
        let all = cases.iter().filter_map(|c| c.of(result));
        match result.is_least() {
            true => all.reduce(f64::min),
            false => all.reduce(f64::max),
        }
    }
}

impl DesignRow {
    pub fn worst(&self, result: &DesignResult) -> Option<f64> {
        self.outcome.worst(result)
    }
}

/// A limit a design does not keep.
#[derive(Clone, Debug, PartialEq)]
pub struct Broken<'a> {
    pub goal: &'a Goal,
    /// None: the design has no such result.
    pub value: Option<f64>,
}

impl ParameterStudy {
    /// The limits its designs are held against: the one looked for first.
    pub fn all_limits(&self) -> impl Iterator<Item = &Goal> {
        self.goal.iter().chain(&self.limits)
    }

    pub fn limit_of(&self, result: &DesignResult) -> Option<&Goal> {
        self.all_limits().find(|g| g.result == *result)
    }

    /// Holds `goal.result` against `goal` from now on.
    pub fn set_limit(&mut self, goal: Goal) {
        let mut all = self.goal.iter_mut().chain(&mut self.limits);
        if let Some(old) = all.find(|g| g.result == goal.result) {
            *old = goal;
        } else if self.goal.is_none() {
            self.goal = Some(goal);
        } else {
            self.limits.push(goal);
        }
    }

    /// `result` has no limit any more.
    pub fn drop_limit(&mut self, result: &DesignResult) {
        self.limits.retain(|g| g.result != *result);
        if self.goal.as_ref().is_some_and(|g| g.result == *result) {
            self.goal = match self.limits.is_empty() {
                true => None,
                false => Some(self.limits.remove(0)),
            };
        }
    }
}

impl Analysis {
    /// What `result` of `study` measures.
    pub fn measures(&self, study: &ParameterStudy, result: &DesignResult) -> Quantity {
        match result {
            DesignResult::VonMises => Quantity::Pressure,
            DesignResult::Displacement => Quantity::Length,
            DesignResult::Frequency => Quantity::Frequency,
            DesignResult::Mass => Quantity::Mass,
            DesignResult::Safety | DesignResult::LoadFactor => Quantity::Real,
            DesignResult::Number(n) => {
                let all = self.study(n.study).map(|s| s.kind.numbers_of_design());
                let own = all.into_iter().flatten().find(|o| o.id == n.id);
                own.map_or(Quantity::Real, |o| o.quantity)
            }
            DesignResult::Formula(_) => {
                let rows = study.outcome.iter().flat_map(|t| &t.rows);
                let mut found = rows.filter_map(|r| self.worked_out(study, r, &r.outcome, result));
                found.next().map_or(Quantity::Real, |v| v.1)
            }
        }
    }

    /// The value of a formula for a design. One formula does not read
    /// another.
    fn worked_out(
        &self,
        study: &ParameterStudy,
        row: &DesignRow,
        outcome: &DesignOutcome,
        result: &DesignResult,
    ) -> Option<(f64, Quantity)> {
        let DesignResult::Formula(id) = result else {
            return None;
        };
        let own = study.formulas.iter().find(|f| f.id == *id)?;
        let value = |r: &Reads| match r {
            Reads::Input {
                document,
                parameter,
            } => {
                let same = |v: &super::Varied| v.document == *document && v.parameter == *parameter;
                let at = study.varied.iter().position(same)?;
                let quantity = self.quantity_of(&study.varied[at]);
                Some((*row.values.get(at)?, quantity))
            }
            Reads::Result(DesignResult::Formula(_)) => None,
            Reads::Result(r) => Some((outcome.worst(r)?, self.measures(study, r))),
        };
        own.formula.value(&value).ok().map(known)
    }

    /// The value of `result` for the design `row` of `study`.
    pub fn result_of(
        &self,
        study: &ParameterStudy,
        row: &DesignRow,
        result: &DesignResult,
    ) -> Option<f64> {
        self.result_in(study, row, &row.outcome, result)
    }

    /// The same from another outcome of it, such as that on finer meshes.
    pub fn result_in(
        &self,
        study: &ParameterStudy,
        row: &DesignRow,
        outcome: &DesignOutcome,
        result: &DesignResult,
    ) -> Option<f64> {
        match result {
            DesignResult::Formula(_) => {
                (self.worked_out(study, row, outcome, result)).map(|found| found.0)
            }
            result => outcome.worst(result),
        }
    }

    /// The limits `row` does not keep; nothing of a design that has no
    /// numbers.
    pub fn broken<'a>(&self, study: &'a ParameterStudy, row: &DesignRow) -> Vec<Broken<'a>> {
        if matches!(row.outcome, DesignOutcome::Failed(_)) {
            return Vec::new();
        }
        let of = |goal: &'a Goal| {
            let value = self.result_of(study, row, &goal.result);
            let kept = value.is_some_and(|v| goal.is_kept(v));
            (!kept).then_some(Broken { goal, value })
        };
        study.all_limits().filter_map(of).collect()
    }

    /// The place of each row in the order of `study`, from 1. Only designs
    /// that keep every limit and have every number of the order have one.
    /// Each number counts by where it lies between the best and the worst of
    /// these designs, times its weight.
    pub fn places(&self, study: &ParameterStudy) -> Vec<Option<usize>> {
        let rows = study.outcome.as_ref().map_or(&[][..], |t| &t.rows);
        let mut out = vec![None; rows.len()];
        if study.order.is_empty() {
            return out;
        }
        let values = |row: &DesignRow| -> Option<Vec<f64>> {
            let all = study.order.iter();
            all.map(|w| self.result_of(study, row, &w.result)).collect()
        };
        let good: Vec<(usize, Vec<f64>)> = (rows.iter().enumerate())
            .filter(|(_, r)| self.broken(study, r).is_empty())
            .filter_map(|(i, r)| Some((i, values(r)?)))
            .collect();
        let part = |wish: usize, v: f64| {
            let all = || good.iter().map(|g| g.1[wish]);
            let least = all().fold(f64::INFINITY, f64::min);
            let most = all().fold(f64::NEG_INFINITY, f64::max);
            let from = match study.order[wish].largest {
                true => most - v,
                false => v - least,
            };
            match most > least {
                true => study.order[wish].weight * from / (most - least),
                false => 0.0,
            }
        };
        let total = |all: &[f64]| -> f64 { all.iter().enumerate().map(|(w, v)| part(w, *v)).sum() };
        let mut found: Vec<(usize, f64)> = good.iter().map(|(i, v)| (*i, total(v))).collect();
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (place, (i, _)) in found.into_iter().enumerate() {
            out[i] = Some(place + 1);
        }
        out
    }
}

#[cfg(test)]
#[path = "design_results_tests.rs"]
mod tests;
