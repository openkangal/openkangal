// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Motion study (docs/design/nonlinear-motion-case.md): bodies that
//! swing, snap through and yield, step by step in time. What it asks for and
//! gives is `kangal_model::analysis::NONLINEAR_MOTION`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{ItemId, Restraint, Settings, Study, NONLINEAR_MOTION};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::behaviour::behaviour;
use crate::engines::breaking::breaking;
use crate::engines::loaded::single;
use crate::engines::{Job, OnMesh, Outcome};
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::motion::{compute_motion_on, Course};
use kangal_analysis::structure::nonlinear::{Ending, Nonlinear, Progress};
use kangal_analysis::structure::{Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::borrow::Cow;

struct MotionEngine;

/// Its progress in stages.
const STAGES: usize = 100;

fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form();
    let own = own.filter(|f| f.of.id == NONLINEAR_MOTION.id);
    own.map(|f| f.settings)
        .ok_or(AnalysisError::BadInput("the settings of the study"))
}

/// What is computed, with the items of the analysis it comes from.
struct On<'a> {
    structure: &'a Structure<'a>,
    materials: &'a [Cow<'a, Material>],
    meshes: &'a [&'a Meshed],
    bodies: &'a [ItemId],
}

/// Says what is missing before a mesh is made.
fn check(study: &Study, asked: &Settings) -> Result<(), AnalysisError> {
    let loaded = study.acting_loads().next().is_some();
    let thrown = ["speed_x", "speed_y", "speed_z"].map(|k| asked.get(k)) != [0.0; 3];
    let moved = |r: &Restraint| {
        let values = match r {
            Restraint::Directions { values, .. } => values,
            _ => return false,
        };
        values.iter().flatten().any(|v| *v != 0.0)
    };
    let moves = study.restraints.iter().any(|r| moved(&r.what));
    let from_rest = asked.chosen("start") == "rest";
    let table = asked.chosen("supports") == "table";
    if table && !moves {
        return Err(refuse(
            "no support is asked to move, so its table over time does nothing: give a restraint a \
             displacement",
        ));
    }
    if moves && !table && from_rest {
        return Err(refuse(
            "a support moves, and nothing says when: choose the table for the supports, or let the \
             motion begin at rest under the loads",
        ));
    }
    if !loaded && !thrown && !moves {
        return Err(refuse(
            "nothing sets the bodies in motion: add a load, or a speed at the start",
        ));
    }
    if !from_rest && study.restraints.is_empty() {
        return Err(refuse(
            "nothing holds the bodies at rest under their loads: add a restraint, or let the \
             motion begin without load",
        ));
    }
    Ok(())
}

fn course(study: &Study, asked: &Settings, bodies: usize, loads: &[Load]) -> Course {
    let from_rest = asked.chosen("start") == "rest";
    let own = match (asked.chosen("loads"), from_rest) {
        ("table", _) => study.course("loads").to_vec(),
        ("off", true) => vec![[0.0, 0.0]],
        ("off", false) => vec![[0.0, 1.0], [0.0, 0.0]],
        // At once.
        (_, true) => vec![[0.0, 1.0]],
        (_, false) => Vec::new(),
    };
    let speed = DVec3::from(["speed_x", "speed_y", "speed_z"].map(|k| asked.get(k)));
    let mut out = Course::until(asked.get("length"));
    out.loaded_start = !from_rest;
    // What is let go is what pushes from outside: a room stays full.
    let stays = asked.chosen("loads") == "off" && !from_rest;
    let table = |load: &Load| match load {
        Load::Room(_) if stays => Vec::new(),
        _ => own.clone(),
    };
    out.loads = loads.iter().map(table).collect();
    if asked.chosen("supports") == "table" {
        out.moved = study.course("supports").to_vec();
    }
    if speed != DVec3::ZERO {
        out.velocities = vec![speed; bodies];
    }
    out.damping = asked.get("damping");
    out.longest = Some(asked.get("longest")).filter(|v| *v > 0.0);
    out.error = 1e-3 * asked.get("error");
    out.calming = 0.01 * asked.get("calming");
    out.frames = asked.count("kept");
    out
}

/// The body whose mesh comes nearest to a place.
fn body_at(meshes: &[&Meshed], at: DVec3) -> usize {
    let away = |m: &&Meshed| {
        let own = m.places().into_iter().map(|p| p.distance_squared(at));
        own.fold(f64::INFINITY, f64::min)
    };
    let all = meshes.iter().map(away).enumerate();
    all.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |b| b.0)
}

fn compute(job: &Job, on: &On, loads: &[Load], watch: &mut Watch) -> Outcome {
    let asked = settings(job.study)?;
    check(job.study, &asked)?;
    let mut notes: Vec<String> = Vec::new();
    let mut behaviours = Vec::with_capacity(on.materials.len());
    for m in on.materials {
        let ways = [asked.is_on("yields"), asked.is_on("large")];
        let (own, note) = behaviour(m, ways, job.kelvin());
        let (own, ends) = breaking(m, own, job.kelvin(), true);
        behaviours.push(own);
        for said in note.into_iter().chain(ends) {
            if !notes.contains(&said) {
                notes.push(said);
            }
        }
    }
    let at = DVec3::from(["at_x", "at_y", "at_z"].map(|k| asked.get(k)));
    let watched = match asked.chosen("record") {
        "point" => vec![(body_at(on.meshes, at), at)],
        _ => Vec::new(),
    };
    let how = Nonlinear {
        behaviours,
        large: asked.is_on("large"),
        watched,
        ..Nonlinear::default()
    };
    let course = course(job.study, &asked, on.structure.bodies.len(), loads);
    let stages = 1 + usize::from(course.loaded_start);
    let mut go_on = |p: &Progress| job.telling.part(p.done(stages), STAGES);
    let r = compute_motion_on(
        on.structure,
        on.meshes,
        loads,
        &how,
        &course,
        watch,
        &mut go_on,
    )?;
    if matches!(r.result.ending, Ending::Stopped) {
        return Err(AnalysisError::Stopped);
    }
    outcome::computed(job, on, &course, r, notes)
}

impl OnMesh for MotionEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn refusal(&self, job: &Job, _solid: &Shape) -> Option<AnalysisError> {
        let asked = settings(job.study);
        asked.and_then(|asked| check(job.study, &asked)).err()
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (structure, loads) = single(job, job.study, solid)?;
        let on = On {
            structure: &structure,
            materials: &[job.material()?],
            meshes: &[meshed],
            bodies: &[],
        };
        compute(job, &on, &loads, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        check(job.study, &settings(job.study)?)?;
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let on = On {
            structure: &case.structure,
            materials: &job.materials(),
            meshes: &on,
            bodies: &case.bodies,
        };
        compute(job, &on, &case.loads, watch)
    }
}
