// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Compute has to run, and in which order
//! (docs/design/study-frame.md, "Compute"): what the targets need and is
//! not up to date, each mesh once, before the first study that uses it.

use crate::graph;
use crate::items::{Analysis, ItemId, ItemKind};
use crate::state::{Missing, States, Status, Why};
use std::collections::{BTreeMap, BTreeSet};

/// What is to be brought up to date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Targets {
    /// The whole graph.
    All,
    /// These items: a mesh, a study, or something that belongs to one.
    Items(Vec<ItemId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    Mesh,
    Solve,
}

/// An earlier result a step reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub item: ItemId,
    pub stamp: String,
}

/// One computation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The mesh or study.
    pub item: ItemId,
    pub kind: StepKind,
    /// The stamp the result will have.
    pub stamp: String,
    /// The mesh, then the studies that feed it.
    pub inputs: Vec<Input>,
}

/// Why something asked for is not computed.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    Incomplete(Vec<Missing>),
    /// The part changed; the change has to be taken over first, or the
    /// result would be of a part that is no longer there.
    PartChanged,
    /// This item it needs is refused.
    Input(ItemId),
    /// There is nothing to compute in such an item.
    NothingToCompute,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub item: ItemId,
    pub why: Refusal,
}

/// The steps of a Compute, in order, and what it leaves out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub refused: Vec<Refused>,
}

/// Works out what bringing `targets` up to date takes. `at_hand` says
/// whether the data of a result (the mesh, the fields) can be read now: a
/// result that is up to date by its stamp, but whose data is gone, is made
/// again only when another step reads it.
pub fn plan(
    doc: &Analysis,
    states: &States,
    targets: &Targets,
    at_hand: &dyn Fn(ItemId, &str) -> bool,
) -> Plan {
    let mut out = Plan::default();
    let mut work: Vec<(ItemId, bool)> = Vec::new();
    match targets {
        Targets::All => {
            work.extend(doc.studies.iter().map(|s| (s.id, false)));
            work.extend(doc.meshes.iter().map(|m| (m.id, false)));
        }
        Targets::Items(ids) => {
            for &id in ids {
                match doc.item(id) {
                    Some((ItemKind::Geometry | ItemKind::Material, _)) | None => {
                        out.refused.push(Refused {
                            item: id,
                            why: Refusal::NothingToCompute,
                        });
                    }
                    Some((_, owner)) => work.push((owner, false)),
                }
            }
        }
    }

    // Everything to run, from the targets back to what they read. The flag
    // says whether the data is read, or only an up to date item is wanted.
    let mut seen: BTreeMap<ItemId, bool> = BTreeMap::new();
    let mut run: BTreeSet<ItemId> = BTreeSet::new();
    while let Some((id, read)) = work.pop() {
        if seen.get(&id).is_some_and(|before| *before || !read) {
            continue;
        }
        seen.insert(id, read);
        let there = || states.stamp(id).is_some_and(|s| at_hand(id, s));
        if (states.is_up_to_date(id) && (!read || there())) || !run.insert(id) {
            continue;
        }
        work.extend(needs(doc, id).into_iter().map(|n| (n, true)));
    }

    let mut refused: BTreeSet<ItemId> = BTreeSet::new();
    let (order, circle) = graph::order(doc);
    let studies = order.into_iter().chain(circle);
    // A mesh stands just before its first study, so that a Cancel leaves as
    // many finished studies as possible; those without one come last.
    let with_meshes =
        studies.flat_map(|s| doc.study(s).and_then(|s| s.mesh).into_iter().chain([s]));
    let mut placed = BTreeSet::new();
    for id in with_meshes.chain(doc.meshes.iter().map(|m| m.id)) {
        if !run.contains(&id) || !placed.insert(id) {
            continue;
        }
        match step(doc, states, id, &run, &placed, &refused) {
            Ok(step) => out.steps.push(step),
            Err(why) => {
                refused.insert(id);
                out.refused.push(Refused { item: id, why });
            }
        }
    }
    out
}

/// What mesh or study `id` reads: the mesh, then the sources, each once.
fn needs(doc: &Analysis, id: ItemId) -> Vec<ItemId> {
    let Some(s) = doc.study(id) else {
        return Vec::new();
    };
    let mut out: Vec<ItemId> = s.mesh.into_iter().collect();
    for f in graph::sources(s) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

fn step(
    doc: &Analysis,
    states: &States,
    id: ItemId,
    run: &BTreeSet<ItemId>,
    placed: &BTreeSet<ItemId>,
    refused: &BTreeSet<ItemId>,
) -> Result<Step, Refusal> {
    match states.status(id) {
        Some(Status::Incomplete(missing)) => return Err(Refusal::Incomplete(missing.clone())),
        Some(Status::OutOfDate(Why::PartChanged)) => return Err(Refusal::PartChanged),
        _ => {}
    }
    let inputs = needs(doc, id);
    // An input to run that has no place yet is in a circle with this one.
    let is_blocked = |n: &ItemId| refused.contains(n) || (run.contains(n) && !placed.contains(n));
    if let Some(blocked) = inputs.iter().copied().find(is_blocked) {
        return Err(Refusal::Input(blocked));
    }
    let stamp_of = |n: ItemId| states.stamp(n).map(str::to_owned);
    let inputs = (inputs.into_iter())
        .map(|item| {
            let stamp = stamp_of(item).ok_or(Refusal::Input(item))?;
            Ok(Input { item, stamp })
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    Ok(Step {
        item: id,
        kind: match doc.study(id) {
            Some(_) => StepKind::Solve,
            None => StepKind::Mesh,
        },
        stamp: stamp_of(id).ok_or(Refusal::NothingToCompute)?,
        inputs,
    })
}
