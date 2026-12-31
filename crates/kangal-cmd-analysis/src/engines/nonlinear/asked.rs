// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a nonlinear case asks of the engine
//! (docs/design/nonlinear-case.md): how the bodies answer, the stages of the
//! loads, the shape at the start and the way beyond the largest load.

use super::super::behaviour::{behaviour, creeping};
use super::super::breaking::breaking;
use super::super::laid::axes_of;
use super::super::temperatures::free_strain;
use super::super::Job;
use super::stepped::{self, Made, Stepped};
use super::{On, NONE};
use crate::analysis::{Behaviour as Joining, Bent, Falling, ItemId, Loading, Study, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::commands::study_feeds::ROOM;
use crate::material::Material;
use crate::values_by_place::stiffer;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    crooked, Behaviour, Between, Follow, Keep, Nonlinear, OwnState, PutRight, Stage, Wear,
    PART_OF_DRAG,
};
use kangal_analysis::structure::{
    compute_buckling_on, BucklingCase, Joint, JointKind, Load, StartGap, Structure,
};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::borrow::Cow;

/// A way that is still not over after so many steps ends.
const STEPS: usize = 300;
/// No place moves further in a step than this part of the size, when nothing
/// else is said.
const STEP: f64 = 0.01;

pub(super) struct Asked {
    pub how: Nonlinear,
    /// What the user should know of the materials.
    pub notes: Vec<String>,
    pub loading: Loading,
    /// A load stands for a time, and the materials creep.
    pub stands: bool,
    /// Of loads that go by steps: how many are done at the end of each stage.
    pub ends: Vec<f64>,
}

/// The bolts of `structure`, in their order: the connection of each joint is
/// in `connections`, with the tension it is tightened to.
fn bolts(job: &Job, structure: &Structure, connections: &[ItemId]) -> Vec<(ItemId, Option<f64>)> {
    let joints = structure.joints.iter().zip(connections);
    let bolts = joints.filter(|(j, _)| matches!(j.kind, JointKind::Bolt(_)));
    let tension = |id: ItemId| match &job.a.connection(id)?.behaviour {
        Joining::Bolt(b) => b.preload,
        _ => None,
    };
    bolts.map(|(_, id)| (*id, tension(*id))).collect()
}

/// Can the faces of this joint be in each other at the start?
fn overlaps(joint: &Joint) -> bool {
    let JointKind::Faces {
        behaviour, start, ..
    } = &joint.kind
    else {
        return false;
    };
    let drawn = match start {
        StartGap::Closed => false,
        StartGap::AsDrawn => true,
        StartGap::Set(gap) => *gap < 0.0,
    };
    behaviour.opens() && drawn
}

/// What the connections lose by rubbing, and which let a pressure in.
fn between(job: &Job, connections: &[ItemId]) -> Vec<Between> {
    let of = |(joint, id): (usize, &ItemId)| {
        let c = job.a.connection(*id)?;
        let wear = c.wear.filter(|_| c.behaviour.rubs()).map(|w| Wear {
            numbers: w.numbers(),
            repeats: w.repeats,
        });
        let enters = c.enters.filter(|_| c.behaviour.lets_in());
        (wear.is_some() || enters.is_some()).then_some(Between {
            joint,
            wear,
            enters,
        })
    };
    connections.iter().enumerate().filter_map(of).collect()
}

/// What is asked of the engine for `loads` loads; `bodies` and `connections`
/// are those the bodies and joints of `structure` come from.
pub(super) fn asked(
    job: &Job,
    structure: &Structure,
    [bodies, connections]: [&[ItemId]; 2],
    loads: usize,
    materials: &[Cow<Material>],
) -> Result<Asked, AnalysisError> {
    let StudyKind::Nonlinear(loading) = job.study.kind else {
        return Err(NONE);
    };
    let stands = loading.hours > 0.0 || job.study.steps_taken().iter().any(|s| s.hours > 0.0);
    if stands && loading.damped {
        return Err(AnalysisError::Condition(
            "weak damping and a load that stands for a time both read the time: switch one off"
                .into(),
        ));
    }
    let (behaviours, mut notes) = behaviours(job, &loading, stands, materials)?;
    let own = own_states(job, bodies)?;
    if loading.bent.is_some() && own.iter().any(Option::is_some) {
        notes.push(BENT_AS_EVEN.into());
    }
    let drag = loading.damped.then_some(PART_OF_DRAG);
    if loading.eased && !structure.joints.iter().any(overlaps) {
        return Err(AnalysisError::Condition(
            "overlaps are to come little by little, but no connection that can part begins as \
             drawn or with an overlap: set the start of one, or switch it off"
                .into(),
        ));
    }
    let (itself, eased) = (loading.itself, loading.eased);
    let between = between(job, connections);
    if job.study.goes_by_steps() {
        let free = job.temperatures().and_then(|f| f.input.free_at);
        let free = free.unwrap_or(ROOM);
        let warm =
            |body: usize, celsius: f64| free_strain(materials, body, celsius + ZERO_CELSIUS, free);
        let of = Made {
            bolts: bolts(job, structure, connections),
            bodies,
            connections,
            warm: &warm,
        };
        let made = |study: &Study| stepped::stages(study, loads, &of);
        let now = made(job.study)?;
        let from = match &job.earlier {
            Some(e) => {
                let before = made(&job.study.up_to_step(e.state.steps)).unwrap_or_default();
                stepped::state(e, &before, &now)
            }
            None => None,
        };
        let Stepped {
            stages,
            ends,
            present,
        } = now;
        let how = Nonlinear {
            behaviours,
            large: loading.large,
            stages,
            drag,
            itself,
            eased,
            between: between.clone(),
            from,
            present,
            own,
            ..Nonlinear::default()
        };
        return Ok(Asked {
            how,
            notes,
            loading,
            stands,
            ends,
        });
    }
    let bolted = |k: &JointKind| matches!(k, JointKind::Bolt(_));
    let tightened = structure.joints.iter().any(|j| bolted(&j.kind));
    let mut stages = Vec::new();
    if tightened {
        stages.push(Stage::tighten("Bolts", loads, 0.0));
    }
    let named = |f: f64| format!("{:.0} % of the loads", 100.0 * f);
    if loading.beyond.is_some() {
        // One stage: its load is found.
        let to = loading.times;
        stages.push(Stage::all(&named(to), loads, to));
    } else {
        let states = loading.states().into_iter();
        stages
            .extend(states.map(|s| Stage::all(&named(s.factor), loads, s.factor).lasting(s.hours)));
    }
    let how = Nonlinear {
        behaviours,
        large: loading.large,
        stages,
        drag,
        itself,
        eased,
        between,
        puts_right: loading.puts_right.then(PutRight::default),
        own,
        ..Nonlinear::default()
    };
    Ok(Asked {
        how,
        notes,
        loading,
        stands,
        ends: Vec::new(),
    })
}

const BENT_AS_EVEN: &str = "the shape it begins bent in is that of bodies that are as stiff \
                            everywhere as their materials say and without stress before the loads";

/// The bodies that are stiffer in some places or have a stress in them before the
/// loads, in the order of `bodies`.
fn own_states(job: &Job, bodies: &[ItemId]) -> Result<Vec<Option<OwnState>>, AnalysisError> {
    let of = |id: &ItemId| {
        let Some(b) = job.a.body(*id).filter(|b| b.has_own_state()) else {
            return Ok(None);
        };
        if b.flaws.is_some() {
            return Err(AnalysisError::Condition(format!(
                "{}: how a body with holes yields is not known: take its holes away in Bodies, or \
                 use a Static study",
                b.name
            )));
        }
        Ok(Some(OwnState {
            stiffer: stiffer(b)?,
            locked: b.locked.unwrap_or_default(),
            axes: axes_of(b.grain)?,
        }))
    };
    bodies.iter().map(of).collect()
}

fn behaviours(
    job: &Job,
    loading: &Loading,
    stands: bool,
    materials: &[Cow<Material>],
) -> Result<(Vec<Behaviour>, Vec<String>), AnalysisError> {
    const NO_CREEP: &str = "no material has values for its creep rate or its relaxation, so a \
                            load that stands changes nothing: enter them in the material, or \
                            switch the standing load off";
    let kelvin = job.kelvin();
    let mut notes: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(materials.len());
    for m in materials {
        let (mut own, note) = behaviour(m, [loading.yields, loading.large], kelvin);
        if stands {
            let crept = creeping(m, own, kelvin);
            own = crept.0;
            // Two bodies of one material say it once.
            notes.extend(crept.1.filter(|n| !notes.contains(n)));
        }
        let (own, ends) = breaking(m, own, kelvin, true);
        out.push(own);
        for said in note.into_iter().chain(ends) {
            if !notes.contains(&said) {
                notes.push(said);
            }
        }
    }
    let creeps = |b: &Behaviour| match b {
        Behaviour::Creeping { .. } | Behaviour::Relaxing { .. } => true,
        Behaviour::Own(law) => law.about().needs_time,
        _ => false,
    };
    if !stands {
        for (m, _) in materials.iter().zip(&out).filter(|(_, b)| creeps(b)) {
            let said = format!(
                "{} flows only while a load stands, and here none does: it is elastic. Let the \
                 load stand",
                m.name
            );
            if !notes.contains(&said) {
                notes.push(said);
            }
        }
    }
    if stands {
        if !out.iter().any(creeps) {
            return Err(AnalysisError::Condition(NO_CREEP.into()));
        }
        if job.temperatures().is_some() {
            notes.push(format!(
                "creep and relaxation are those at {:.0} \u{b0}C, the temperature of the materials, everywhere",
                kelvin - ZERO_CELSIUS
            ));
        }
    }
    Ok((out, notes))
}

/// The last stage looks for its load; every step is kept, because the way
/// between is what is asked for.
pub(super) fn follow(how: &mut Nonlinear, way: Falling, meshes: &[&Meshed]) {
    let largest = if way.step > 0.0 {
        way.step
    } else {
        STEP * size(meshes)
    };
    if let Some(last) = how.stages.last_mut() {
        last.follow = Some(Follow {
            down_to: way.down_to,
            steps: STEPS,
            largest,
        });
    }
    how.keep = Keep::All;
}

/// The diagonal of the box around the meshes, mm.
fn size(meshes: &[&Meshed]) -> f64 {
    let mut nodes = meshes.iter().flat_map(|m| m.places());
    let first = nodes.next().unwrap_or(DVec3::ZERO);
    let (low, high) = nodes.fold((first, first), |(low, high), p| (low.min(p), high.max(p)));
    low.distance(high)
}

/// How far each node is off before any load, and what is to be said of it.
pub(super) fn start_shape(
    bent: Bent,
    on: &On,
    loads: &[Load],
    watch: &mut Watch,
) -> Result<(Vec<DVec3>, String), AnalysisError> {
    let shape = bent.shape as usize;
    let case = BucklingCase {
        growing: loads.to_vec(),
        positive: shape,
        ..BucklingCase::default()
    };
    let found = compute_buckling_on(on.structure, on.meshes, &case, watch)?;
    let own = found.factors.get(shape - 1).ok_or_else(|| {
        AnalysisError::Condition(format!(
            "it cannot begin bent: these loads have no buckling shape {shape}"
        ))
    })?;
    let said = format!(
        "it begins bent by {} mm as buckling shape {shape}, which belongs to {:.3} times the loads",
        bent.by, own.factor
    );
    Ok((crooked(own, bent.by), said))
}
