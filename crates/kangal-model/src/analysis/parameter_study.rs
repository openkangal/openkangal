// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameter studies (docs/design/parameter-study.md): the cases of the
//! analysis computed for several values of parameters of the analysed
//! document, and the value at which a result reaches a limit. The design
//! itself is not changed; the numbers of each design are kept with the
//! stamps of what they were computed from.

use super::formula::assigned;
use super::kept::is_usual;
use super::{
    Analysis, DesignPlan, DesignResult, Formula, Goal, InputScatter, ItemId, Measurement,
    NoDesigns, Reads, Relation, ResultFormula, StudyNumbers, Wish,
};
use crate::material::Material;
use crate::params::expr::FormulaError;
use crate::params::{ParamKind, ParamRef};
use crate::units::Quantity;
use serde::{Deserialize, Serialize};

/// Several designs computed one after the other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParameterStudy {
    pub id: ItemId,
    /// `Parameter Study.1`.
    pub name: String,
    pub varied: Vec<Varied>,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub designs: Designs,
    /// A plan of designs in the place of `designs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<DesignPlan>,
    /// The designs get the mesh of the design as it is, moved to their shape, as long as
    /// its worst element keeps this part of its quality; none: each is meshed anew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<f64>,
    /// The cases computed; none named: all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<ItemId>,
    /// The limit whose parameter value is looked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    /// More limits the designs are held against.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Goal>,
    /// What makes one design better than another; none: they have no order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<Wish>,
    /// Results worked out from others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formulas: Vec<ResultFormula>,
    /// How the inputs scatter from part to part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scatter: Vec<InputScatter>,
    /// What must hold between inputs: designs that break one are left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// What was measured, to find unknown inputs back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measurement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<DesignTable>,
}

/// A parameter and the values it gets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Varied {
    /// The permanent id of the part or product that has it; empty: a number
    /// (`analysis_numbers.rs`) or a material (`material_inputs.rs`) of the
    /// analysis itself.
    pub document: String,
    pub parameter: ParamRef,
    /// As it was shown when it was chosen (`Pad.1\FirstLimit\Length`).
    pub name: String,
    pub kind: ParamKind,
    pub values: VariedValues,
}

/// mm, radians or the number; of a number of the analysis in the unit its
/// quantity is held in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum VariedValues {
    /// So many values at equal steps, both ends among them.
    Range {
        from: f64,
        to: f64,
        count: u32,
    },
    List(Vec<f64>),
    /// These materials: a design has the place of one of them as its value.
    Materials(Vec<Material>),
    /// It follows from other inputs, and makes no designs of its own.
    Formula(Formula),
}

/// Which designs the values of several parameters make.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Designs {
    /// Each value of one with each of the others.
    #[default]
    Every,
    /// The first values together, then the second ones; the shortest list
    /// ends it.
    Together,
}

/// What came out, a row for each design.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignTable {
    /// What was computed: the stamps of the design as it was and of every
    /// row. The rows hold while the analysis has one of them: a row given
    /// to the model does not make the others wrong.
    pub stamps: Vec<String>,
    /// The cases computed, in the order the rows have them.
    pub cases: Vec<ItemId>,
    /// The element sizes every design has where the analysis leaves them to
    /// the program: those of the design the table began with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sizes: Vec<DesignSize>,
    /// [`ParameterStudy::follow`] when the rows were computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<f64>,
    pub rows: Vec<DesignRow>,
}

/// The element size of a mesh, or of a body of a structure, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignSize {
    /// The mesh or the body.
    pub of: ItemId,
    pub size: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignRow {
    /// A value of each varied parameter, in their order.
    pub values: Vec<f64>,
    pub outcome: DesignOutcome,
    /// What it gave once more on meshes one step finer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finer: Option<Box<DesignOutcome>>,
    /// Its mesh followed that of the design as it is, and its worst element keeps this
    /// part of its quality.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_kept: Option<f64>,
    /// Its mesh was to follow and was made anew: why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meshed_anew: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DesignOutcome {
    Solved {
        /// kg.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mass: Option<f64>,
        cases: Vec<CaseNumbers>,
        /// Everything each case gives.
        numbers: Vec<StudyNumbers>,
    },
    /// Why it could not be computed.
    Failed(String),
}

/// The numbers of one case; those it does not give are absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaseNumbers {
    /// MPa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub von_mises: Option<f64>,
    /// mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub displacement: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safety: Option<f64>,
    /// Hz.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frequency: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_factor: Option<f64>,
}

impl VariedValues {
    /// The fewest and the most values of a range.
    pub const COUNT: [u32; 2] = [2, 100];

    /// The values in their order, whole numbers for `kind` integer; of
    /// materials their places. A formula has none of its own.
    pub fn in_order(&self, kind: ParamKind) -> Vec<f64> {
        let mut out = match self {
            VariedValues::List(values) => values.clone(),
            VariedValues::Range { from, to, count } => {
                let steps = count.saturating_sub(1).max(1);
                let at = |i| from + (to - from) * f64::from(i) / f64::from(steps);
                (0..=steps).map(at).collect()
            }
            VariedValues::Materials(all) => (0..all.len()).map(|i| i as f64).collect(),
            VariedValues::Formula(_) => Vec::new(),
        };
        if kind == ParamKind::Integer {
            out.iter_mut().for_each(|v| *v = v.round());
        }
        out
    }

    /// The same, each once.
    pub fn all(&self, kind: ParamKind) -> Vec<f64> {
        let mut out = self.in_order(kind);
        let mut seen: Vec<f64> = Vec::new();
        out.retain(|v| {
            let new = !seen.contains(v);
            seen.push(*v);
            new
        });
        out
    }

    fn is_usable(&self) -> bool {
        match self {
            VariedValues::List(values) => values.iter().all(|v| v.is_finite()),
            VariedValues::Range { from, to, count } => {
                let [least, most] = VariedValues::COUNT;
                from.is_finite() && to.is_finite() && (least..=most).contains(count)
            }
            VariedValues::Materials(all) => all.iter().all(Material::is_valid),
            VariedValues::Formula(f) => f.is_usable(),
        }
    }
}

impl ParameterStudy {
    /// The base of its name.
    pub const BASE: &'static str = "Parameter Study";
    /// The most designs of one study.
    pub const MOST_DESIGNS: usize = 500;
    /// The part of its quality a mesh keeps that follows, unless another one is asked for.
    pub const KEPT: f64 = 0.5;

    /// The values of each design of `study` in analysis `a`: one of every
    /// varied parameter. Else why there are none.
    pub fn wanted(&self, a: &Analysis) -> Result<Vec<Vec<f64>>, NoDesigns> {
        Ok(self.designs_of(a)?.0)
    }

    /// How many designs break a relation between the inputs.
    pub fn left_out(&self, a: &Analysis) -> usize {
        self.designs_of(a).map_or(0, |d| d.1)
    }

    /// The designs that are computed, and how many break a relation.
    fn designs_of(&self, a: &Analysis) -> Result<(Vec<Vec<f64>>, usize), NoDesigns> {
        let formula = |v: &Varied| matches!(v.values, VariedValues::Formula(_));
        if self.varied.is_empty() {
            return Ok((Vec::new(), 0));
        }
        // A formula stands in with one value until the others are known.
        let list = |v: &Varied, all: Vec<f64>| if formula(v) { vec![0.0] } else { all };
        let mut out: Vec<Vec<f64>> = vec![Vec::new()];
        if let Some(laid) = self.laid() {
            out = self.planned_rows(&laid.map_err(NoDesigns::Plan)?);
        } else if self.designs == Designs::Together {
            let given = self.varied.iter().filter(|v| !formula(v));
            let lists = given.map(|v| v.values.in_order(v.kind).len());
            let count = lists.min().unwrap_or(1);
            let row = |i: usize| {
                let one = |v: &Varied| match formula(v) {
                    true => 0.0,
                    false => v.values.in_order(v.kind)[i],
                };
                self.varied.iter().map(one).collect()
            };
            out = (0..count.min(Self::MOST_DESIGNS + 1)).map(row).collect();
        } else {
            for v in &self.varied {
                let list = list(v, v.values.all(v.kind));
                let longer = |row: &Vec<f64>| {
                    let with = |v: &f64| row.iter().copied().chain([*v]).collect::<Vec<f64>>();
                    list.iter().map(with).collect::<Vec<_>>()
                };
                out = out.iter().flat_map(longer).collect();
                // More than can be computed is refused; it need not be listed.
                out.truncate(Self::MOST_DESIGNS + 1);
            }
        }
        for row in &mut out {
            self.fill_formulas(a, row)?;
        }
        let mut seen: Vec<Vec<f64>> = Vec::new();
        for row in out {
            if !seen.contains(&row) {
                seen.push(row);
            }
        }
        let count = seen.len();
        if count > Self::MOST_DESIGNS {
            // Not all of them are listed: those left would not be all.
            return Ok((seen, 0));
        }
        let mut kept = Vec::with_capacity(count);
        for row in seen {
            if self.keeps_relations(a, &row)? {
                kept.push(row);
            }
        }
        let left_out = count - kept.len();
        Ok((kept, left_out))
    }

    /// Works out the values of `row` that follow from others of it.
    pub fn fill_formulas(&self, a: &Analysis, row: &mut [f64]) -> Result<(), FormulaError> {
        let given = row.to_vec();
        for (at, v) in self.varied.iter().enumerate() {
            let VariedValues::Formula(f) = &v.values else {
                continue;
            };
            let value = |r: &Reads| {
                let i = self.varied.iter().position(|v| v.is_read_as(r))?;
                // One formula does not read another.
                let own = &self.varied[i];
                let is_given = !matches!(own.values, VariedValues::Formula(_));
                is_given.then(|| (given[i], a.quantity_of(own)))
            };
            row[at] = assigned(f.value(&value)?, v.kind, a.quantity_of(v))?;
        }
        Ok(())
    }

    fn is_usable(&self) -> bool {
        let columns = |r: &DesignRow| {
            r.values.len() == self.varied.len() && r.values.iter().all(|v| v.is_finite())
        };
        self.varied.iter().all(|v| v.values.is_usable())
            && self.all_limits().all(|g| g.limit.is_finite())
            && (self.order.iter()).all(|w| w.weight.is_finite() && w.weight >= 0.0)
            && self.formulas.iter().all(|f| f.formula.is_usable())
            && self.is_sound_beside()
            && (self.outcome.iter()).all(|t| t.rows.iter().all(columns))
    }
}

impl Varied {
    fn is_read_as(&self, r: &Reads) -> bool {
        matches!(r, Reads::Input { document, parameter }
            if *document == self.document && *parameter == self.parameter)
    }
}

impl Analysis {
    /// What the values of `v` measure.
    pub fn quantity_of(&self, v: &Varied) -> Quantity {
        let own = v.document.is_empty().then(|| self.own_number(&v.parameter));
        own.flatten().map_or(v.kind.quantity(), |n| n.1)
    }

    pub fn parameter_study(&self, id: ItemId) -> Option<&ParameterStudy> {
        self.parameter_studies.iter().find(|p| p.id == id)
    }

    /// The studies of analysis `self` that `study` computes, in tree order.
    pub fn cases_of(&self, study: &ParameterStudy) -> Vec<ItemId> {
        let named = |id: &ItemId| study.cases.is_empty() || study.cases.contains(id);
        self.studies.iter().map(|s| s.id).filter(named).collect()
    }

    /// Cases that are gone are no longer computed; one that had only those
    /// goes back to all of them.
    pub(super) fn drop_lost_cases(&mut self) {
        let known: Vec<ItemId> = self.studies.iter().map(|s| s.id).collect();
        for p in &mut self.parameter_studies {
            p.cases.retain(|c| known.contains(c));
            let is_there = |r: &DesignResult| match r {
                DesignResult::Number(n) => known.contains(&n.study),
                _ => true,
            };
            p.order.retain(|w| is_there(&w.result));
            let gone: Vec<DesignResult> = (p.all_limits().map(|g| g.result.clone()))
                .filter(|r| !is_there(r))
                .collect();
            gone.iter().for_each(|r| p.drop_limit(r));
        }
    }

    /// The name of a parameter study that cannot be used, if there is one.
    pub(super) fn bad_parameter_study(&self) -> Option<&str> {
        let bad = |p: &&ParameterStudy| {
            !p.is_usable() || p.cases.iter().any(|c| self.study(*c).is_none())
        };
        self.parameter_studies
            .iter()
            .find(bad)
            .map(|p| p.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varied(values: VariedValues) -> Varied {
        Varied {
            document: "part".into(),
            parameter: ParamRef::User(crate::params::ParamId(1)),
            name: "Length.1".into(),
            kind: ParamKind::Length,
            values,
        }
    }

    #[test]
    fn the_designs_are_every_combination_or_go_row_by_row() {
        let range = VariedValues::Range {
            from: 2.0,
            to: 4.0,
            count: 3,
        };
        let mut study = ParameterStudy {
            varied: vec![
                varied(range.clone()),
                varied(VariedValues::List(vec![1.0, 5.0])),
            ],
            ..ParameterStudy::default()
        };
        let a = Analysis::new();
        let every = study.wanted(&a).unwrap();
        assert_eq!(every.len(), 6);
        assert_eq!(every[1], [2.0, 5.0]);
        assert_eq!(every[5], [4.0, 5.0]);
        study.designs = Designs::Together;
        assert_eq!(study.wanted(&a).unwrap(), [[2.0, 1.0], [3.0, 5.0]]);
        // Of a table a value may come twice.
        study.varied[0].values = VariedValues::List(vec![2.0, 2.0, 3.0]);
        study.varied[1].values = VariedValues::List(vec![1.0, 5.0, 5.0]);
        let rows = [[2.0, 1.0], [2.0, 5.0], [3.0, 5.0]];
        assert_eq!(study.wanted(&a).unwrap(), rows);
        // Whole numbers that fall together count once.
        let whole = VariedValues::Range {
            from: 1.0,
            to: 3.0,
            count: 9,
        };
        assert_eq!(whole.all(ParamKind::Integer), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn the_case_that_decides_gives_the_value_of_a_design() {
        let case = |von_mises, safety| CaseNumbers {
            von_mises: Some(von_mises),
            safety: Some(safety),
            ..CaseNumbers::default()
        };
        let row = DesignRow {
            values: vec![2.0],
            outcome: DesignOutcome::Solved {
                mass: Some(0.4),
                cases: vec![case(100.0, 2.5), case(50.0, 5.0)],
                numbers: Vec::new(),
            },
            finer: None,
            mesh_kept: None,
            meshed_anew: None,
        };
        assert_eq!(row.worst(&DesignResult::VonMises), Some(100.0));
        assert_eq!(row.worst(&DesignResult::Safety), Some(2.5));
        assert_eq!(row.worst(&DesignResult::Mass), Some(0.4));
        assert_eq!(row.worst(&DesignResult::Frequency), None);
    }

    #[test]
    fn an_input_follows_from_another() {
        let a = Analysis::new();
        let mut wall = varied(VariedValues::List(Vec::new()));
        wall.parameter = ParamRef::User(crate::params::ParamId(2));
        let first = varied(VariedValues::List(vec![20.0, 40.0]));
        let read = Reads::Input {
            document: first.document.clone(),
            parameter: first.parameter.clone(),
        };
        let find = |name: &str| (name == "D").then(|| read.clone());
        wall.values = VariedValues::Formula(Formula::read("D / 10 + 1 mm", &find).unwrap());
        let mut study = ParameterStudy {
            varied: vec![wall, first],
            ..ParameterStudy::default()
        };
        let rows = [[3.0, 20.0], [5.0, 40.0]];
        assert_eq!(study.wanted(&a).unwrap(), rows);
        study.designs = Designs::Together;
        assert_eq!(study.wanted(&a).unwrap(), rows);
        // What it reads is gone.
        study.varied.pop();
        assert!(study.wanted(&a).is_err());
    }
}
