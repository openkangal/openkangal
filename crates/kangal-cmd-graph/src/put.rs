// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of a chain into the analysis they are of (docs/design/
//! design-loop.md, "Results into the analysis"). A result counts for a study
//! of the analysis exactly when both have the same stamp; a study the chain
//! computed with other values is added with these.

use crate::analysis::{Analysis, ItemId, OwnMaterial, Study};
use crate::analysis_sensors::beside;
use crate::analysis_source::Source;
use crate::analysis_state::stamp;
use crate::chain_results::{ChainResults, ComputedStudy, Put};
use crate::graph_source::Named;
use crate::material::Material;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Why a result stays out, as a text key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// Loaded by the result of another analysis, which this one has not.
    Brought,
    /// The design or the analysis is not the one it was computed for.
    Other,
    /// What it goes on from stays out.
    Before,
}

impl Why {
    pub fn key(self) -> &'static str {
        match self {
            Why::Brought => "graph_put_brought",
            Why::Other => "graph_put_other",
            Why::Before => "graph_put_before",
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Found {
    /// The names of the studies of the analyses that have results now.
    pub into: Vec<String>,
    /// The others, by the names they have in the chain.
    pub left: Vec<(String, Why)>,
}

impl Found {
    /// The same study can come out of two runs.
    fn add(&mut self, study: Option<&Study>) {
        let name = study.map(|s| s.name.clone());
        self.into.extend(name.filter(|n| !self.into.contains(n)));
    }
}

/// The studies the tasks `chain` need, of `own`.
fn needed(own: &ChainResults, chain: &[u64]) -> BTreeSet<ItemId> {
    let tasks = own.tasks.iter().filter(|t| chain.contains(&t.0));
    let mut out: BTreeSet<ItemId> = tasks.map(|t| t.2).collect();
    let mut before = 0;
    while out.len() > before {
        before = out.len();
        for c in own.studies.iter().rev() {
            if out.contains(&c.study.id) {
                out.extend(c.study.inputs.iter().map(|i| i.from));
                out.extend(c.study.back.iter().map(|b| b.from));
            }
        }
    }
    out
}

/// What the results `all` of the tasks `chain` make of analysis `named`. Of
/// a task several runs solved the first one counts.
pub(crate) fn put(
    named: &Named,
    all: &[&ChainResults],
    chain: &[u64],
    found: &mut Found,
) -> Option<Put> {
    let (a, source) = (named.document.analysis()?, named.source.as_ref()?);
    let mut out = Put {
        before: named.document.clone(),
        analysis: a.clone(),
        fields: Vec::new(),
    };
    let mut open = chain.to_vec();
    for own in all {
        let needed = needed(own, &open);
        open.retain(|key| own.tasks.iter().all(|t| t.0 != *key));
        // Where each study of the chain is in the analysis.
        let mut places: BTreeMap<ItemId, ItemId> = BTreeMap::new();
        for c in own.studies.iter().filter(|c| needed.contains(&c.study.id)) {
            match one(&mut out, source, c, &places) {
                Ok(id) => {
                    places.insert(c.study.id, id);
                    found.add(out.analysis.study(id));
                }
                Err(why) => found.left.push((c.study.name.clone(), why)),
            }
        }
    }
    (out.analysis != *a || !out.fields.is_empty()).then_some(out)
}

/// Puts `c` into the analysis and returns the study that has it.
fn one(
    out: &mut Put,
    source: &Source,
    c: &ComputedStudy,
    places: &BTreeMap<ItemId, ItemId>,
) -> Result<ItemId, Why> {
    if c.brought {
        return Err(Why::Brought);
    }
    let solution = c.study.solution.clone().ok_or(Why::Other)?;
    let mut next = Study {
        solution: None,
        ..c.study.clone()
    };
    for input in &mut next.inputs {
        input.from = *places.get(&input.from).ok_or(Why::Before)?;
    }
    let same = |s: &Study| s.kind == next.kind && stamp(&out.analysis, s, source) == solution.stamp;
    let itself = out.analysis.study(next.id).filter(|s| same(s));
    let known = itself.or_else(|| out.analysis.studies.iter().find(|s| same(s)));
    let id = match known.map(|s| s.id) {
        Some(id) => id,
        // Those that answer each other cannot be added one by one.
        None if !next.back.is_empty() => return Err(Why::Other),
        None => {
            let mut a = out.analysis.clone();
            if a.meshes.iter().all(|m| m.id != next.mesh) {
                return Err(Why::Other);
            }
            next.material = c.material.as_ref().map(|m| material(&mut a, m));
            let id = added(&mut a, next);
            let new = a.study(id).ok_or(Why::Other)?;
            if a.links_hold().is_err() || stamp(&a, new, source) != solution.stamp {
                return Err(Why::Other);
            }
            out.analysis = a;
            id
        }
    };
    if let Some(fields) = &c.fields {
        let own = (id, solution.stamp.clone(), Arc::clone(fields));
        out.fields.push(own);
    }
    let numbers = (out.analysis.study(id))
        .map(|s| beside(&out.analysis, s, &solution, source))
        .unwrap_or_default();
    if let Some(s) = out.analysis.study_mut(id) {
        s.keep_solution(solution, &numbers);
    }
    Ok(id)
}

/// `m` among the materials of the analysis' own.
fn material(a: &mut Analysis, m: &Material) -> ItemId {
    if let Some(own) = a.materials.iter().find(|o| o.material == *m) {
        return own.id;
    }
    let id = a.new_id();
    a.materials.push(OwnMaterial {
        id,
        material: m.clone(),
    });
    id
}

/// Adds `s` as a study of its own: with a new name and number.
fn added(a: &mut Analysis, s: Study) -> ItemId {
    let id = a.add_study(s.kind, s.mesh, s.material);
    if let Some(new) = a.study_mut(id) {
        *new = Study {
            id,
            name: new.name.clone(),
            number: new.number,
            sensors: std::mem::take(&mut new.sensors),
            place: None,
            runs: Vec::new(),
            kept: Vec::new(),
            ..s
        };
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Input, StudyKind};

    fn solved(id: ItemId, from: &[ItemId]) -> ComputedStudy {
        let mut a = Analysis::new();
        let mesh = a.meshes[0].id;
        let own = a.add_study(StudyKind::Static, mesh, None);
        let mut study = a.study(own).unwrap().clone();
        study.id = id;
        study.inputs = from.iter().map(|f| Input::new(*f, "solution")).collect();
        ComputedStudy {
            study,
            material: None,
            fields: None,
            brought: false,
        }
    }

    #[test]
    fn what_goes_into_a_task_is_needed_too() {
        let own = ChainResults {
            document: String::new(),
            tasks: vec![(70, 0, 3), (71, 0, 4)],
            studies: vec![
                solved(1, &[]),
                solved(2, &[1]),
                solved(3, &[2]),
                solved(4, &[]),
            ],
        };
        assert_eq!(needed(&own, &[70]), BTreeSet::from([1, 2, 3]));
        assert_eq!(needed(&own, &[71]), BTreeSet::from([4]));
        assert!(needed(&own, &[5]).is_empty());
    }

    #[test]
    fn an_added_study_has_a_name_of_its_own() {
        let mut a = Analysis::with_static_case();
        let mut s = a.studies[0].clone();
        s.curve = vec![[1.0, 2.0]];
        let id = added(&mut a, s);
        let new = a.study(id).unwrap();
        assert_ne!(new.name, a.studies[0].name);
        assert_ne!(new.number, a.studies[0].number);
        assert_eq!(new.curve, [[1.0, 2.0]]);
    }
}
