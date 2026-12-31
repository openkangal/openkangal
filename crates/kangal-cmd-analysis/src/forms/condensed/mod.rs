// SPDX-License-Identifier: AGPL-3.0-or-later
//! Condensed Part study (docs/design/condensed-parts.md): a part brought down
//! to the places it is joined at. What it asks for and gives is
//! `kangal_model::analysis::CONDENSED`; [`given`] hands it to the studies that
//! take it, [`housing`] to the rotor that stands on it.

mod given;
mod help;
mod housing;
mod outcome;
mod window;

pub(super) use given::{places_of, Given, KeptOn};
pub(crate) use housing::{beside, under};
pub(super) use window::WINDOW;

use crate::analysis::{ItemId, Load as Kept, Settings, Study, CONDENSED, KEPT_PLACE};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::loaded::single;
use crate::engines::{on_faces, Job, OnMesh, Outcome};
use kangal_analysis::structure::{condense_on, CondensePlan, KeptPlace, Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use kangal_condensed::{BendRequest, Motions, Way};
use outcome::Found;
use std::f64::consts::TAU;

struct CondensedEngine;

/// Motions are kept up to so many times the highest frequency wanted.
const BEYOND: f64 = 2.0;
/// Shapes a part may bend in; more make a mechanism slow.
const MOST_SHAPES: usize = 40;

fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().filter(|f| f.of.id == CONDENSED.id);
    own.map(|f| f.settings)
        .ok_or(AnalysisError::BadInput("the settings of the part"))
}

/// The one body with what is on it.
struct Own<'a> {
    structure: Structure<'a>,
    loads: Vec<Load>,
    places: Vec<KeptPlace>,
    /// Its item, when the analysis lists its bodies.
    bodies: Vec<ItemId>,
    notes: Vec<String>,
}

/// The kept places of the study on `body`, by the numbers of its faces.
fn places(job: &Job, on: Vec<KeptOn>) -> Vec<KeptPlace> {
    let stiff: Vec<bool> = (job.study.loads.iter())
        .filter_map(|l| match &l.what {
            Kept::Form(f) if f.of.id == KEPT_PLACE.id => Some(f.settings.chosen("joins")),
            _ => None,
        })
        .map(|joins| joins == "stiff")
        .collect();
    let of = |(p, stiff): (KeptOn, bool)| {
        let own = p.faces.into_iter();
        let face = |(_, face)| kangal_analysis::structure::BodyFace { body: 0, face };
        KeptPlace {
            name: p.name,
            faces: own.map(face).collect(),
            at: None,
            stiff,
        }
    };
    on.into_iter().zip(stiff).map(of).collect()
}

/// `structure` and `loads` with body `k` alone.
fn alone<'a>(
    mut structure: Structure<'a>,
    loads: Vec<Load>,
    k: usize,
) -> Result<(Structure<'a>, Vec<Load>, bool), AnalysisError> {
    let mut dropped = !structure.joints.is_empty();
    let only = |faces: &mut Vec<kangal_analysis::structure::BodyFace>| {
        let before = faces.len();
        faces.retain(|f| f.body == k);
        faces.iter_mut().for_each(|f| f.body = 0);
        before - faces.len()
    };
    let mut kept = Vec::new();
    for mut load in loads {
        if let Load::Faces { faces, .. } = &mut load {
            let gone = only(faces);
            if faces.is_empty() {
                dropped = true;
                continue;
            }
            if gone > 0 {
                return Err(refuse(
                    "a load stands on the condensed part and on another one: give each its own",
                ));
            }
        }
        kept.push(load);
    }
    structure.bodies = vec![structure.bodies.swap_remove(k)];
    structure.joints = Vec::new();
    structure.masses = Vec::new();
    for r in &mut structure.restraints {
        only(&mut r.faces);
        r.narrow.retain(|n| n.0 == k);
        r.narrow.iter_mut().for_each(|n| n.0 = 0);
    }
    (structure.restraints).retain(|r| !r.faces.is_empty() || !r.narrow.is_empty());
    Ok((structure, kept, dropped))
}

fn compute(job: &Job, own: Own, meshed: &Meshed, watch: &mut Watch) -> Outcome {
    let s = settings(job.study)?;
    let speed = |id: &str| TAU * s.get(id);
    let held = !own.structure.restraints.is_empty();
    let bends = s.is_on("bends") && !held;
    let plan = CondensePlan {
        places: &own.places,
        loads: &own.loads,
        way: match s.chosen("way") {
            "free" => Way::Free,
            _ => Way::Held,
        },
        motions: match s.chosen("keeps") {
            "count" => Motions::Count(s.count("motions")),
            _ => Motions::UpTo(BEYOND * speed("highest")),
        },
        bends: bends.then(|| BendRequest {
            most: MOST_SHAPES,
            quickest: speed("quickest"),
            stiffens: s.is_on("stiffens"),
        }),
        shown: s.count("shown"),
    };
    let part = condense_on(&own.structure, meshed, &plan, watch)?;
    let mut notes = own.notes;
    if held && s.is_on("bends") {
        notes.push("it is held, so it can carry a rotor but not bend in a mechanism".into());
    }
    let found = Found {
        settings: &s,
        names: own.places.iter().map(|p| p.name.clone()).collect(),
        notes,
        part,
    };
    let mut out = found.computed(job, meshed, &own.bodies)?;
    out.fields = on_faces(out.fields, &[meshed]);
    Ok(out)
}

impl OnMesh for CondensedEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (mut structure, loads) = single(job, job.study, solid)?;
        structure.masses = Vec::new();
        let own = Own {
            structure,
            loads,
            places: places(job, places_of(job, job.study, &[solid])),
            bodies: Vec::new(),
            notes: Vec::new(),
        };
        compute(job, own, meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let taking = crate::analysis_bodies::taking(job.a, job.source);
        let solids: Vec<&Shape> = taking.iter().map(|t| t.solid).collect();
        let on = places_of(job, job.study, &solids);
        let body = given::one_body(&on)?;
        let id = taking[body].entry.id;
        let (structure, loads, dropped) = alone(case.structure, case.loads, body)?;
        let mut notes = Vec::new();
        if dropped {
            let name = &taking[body].entry.name;
            notes.push(format!(
                "only {name} is condensed: connections and what stands on other bodies do not count"
            ));
        }
        let own = Own {
            structure,
            loads,
            places: places(job, on),
            bodies: vec![id],
            notes,
        };
        let made = meshes.make(job.a, job.study, Some(id), watch)?;
        let meshed = made.first().ok_or(AnalysisError::BadInput("the mesh"))?;
        compute(job, own, meshed, watch)
    }
}
