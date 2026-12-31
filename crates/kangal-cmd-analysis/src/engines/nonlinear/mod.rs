// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Static study (docs/design/nonlinear-case.md): bodies that yield, creep,
//! bend far or are of rubber, on the way of their loads.
//!
//! `asked.rs` says what the engine is to do, `stepped.rs` turns a table of
//! steps into its stages and goes on from an earlier run, `values.rs` reads what
//! came out, `unloaded.rs` looks for the shape before the loads.

mod asked;
mod stepped;
mod unloaded;
mod values;

pub(crate) use stepped::Earlier;

use super::finer::Place;
use super::loaded::single;
use super::temperatures::under;
use super::{on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{ItemId, JointDetail, JointValue, NonlinearValues, Study, StudyKind, Values};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::{case_of, solved_bodies};
use crate::build::Shape;
use crate::joint_rating::fastener_values;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::finer::{Followed, Judged};
use kangal_analysis::structure::errors::{state_errors, State};
use kangal_analysis::structure::nonlinear::{
    check_nonlinear, compute_nonlinear_on, ContactState, Ending, Nonlinear, NonlinearResult,
    Progress,
};
use kangal_analysis::structure::{Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::borrow::Cow;
use std::sync::Arc;

pub(super) struct NonlinearEngine;

const NONE: AnalysisError = AnalysisError::BadInput("the way of the loads");

/// Its progress in stages: the loads come so far step by step.
const STAGES: usize = 100;
/// Said of what a connection carries.
const AT_THE_END: &str = "What it carries in the last state";
const HALF_A_TURN: &str =
    "It turned by nearly half a turn: a spring against its turning counts up to there only";

/// Whether a joint turned so far that its angle may have begun anew.
fn turned_far(of: &JointValue) -> bool {
    match &of.detail {
        Some(JointDetail::Motion { motion, .. }) => motion[3..].iter().any(|a| a.abs() > 2.8),
        _ => false,
    }
}

impl OnMesh for NonlinearEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (structure, loads) = single(job, job.study, solid)?;
        let own = [job.material()?];
        let loads = under(job, &loads, &job.warmed_mesh(), &[meshed], &own)?;
        let on = On {
            structure: &structure,
            materials: &own,
            meshes: &[meshed],
            bodies: &[],
            connections: &[],
        };
        let mut out = compute(job, &on, &loads, watch)?;
        // As with other cases on a single solid.
        out.parts.bodies.clear();
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let own = job.materials();
        // What cannot be computed is said before the meshes are made.
        let count = case.loads.len();
        let asked = asked::asked(
            job,
            &case.structure,
            [&case.bodies, &case.connections],
            count,
            &own,
        )?;
        check_nonlinear(&case.structure, &case.loads, &asked.how)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let from = job.heated_meshes(meshes, watch)?;
        let from: Vec<&Meshed> = from.iter().map(|m| &**m).collect();
        let loads = under(job, &case.loads, &from, &on, &own)?;
        let on = On {
            structure: &case.structure,
            materials: &own,
            meshes: &on,
            bodies: &case.bodies,
            connections: &case.connections,
        };
        compute(job, &on, &loads, watch)
    }

    fn judge(
        &self,
        job: &Job,
        place: Place,
        on: &[&Meshed],
        out: &Computed,
        watch: &mut Watch,
    ) -> Result<Judged, AnalysisError> {
        let Values::Nonlinear(v) = &out.values else {
            return Err(NONE);
        };
        let StudyKind::Nonlinear(loading) = job.study.kind else {
            return Err(NONE);
        };
        let states = telling(v, &out.fields.steps);
        let large = loading.large;
        let stopped = watch.stopped;
        let errors = match place {
            Place::Solid(solid) => {
                let (structure, loads) = single(job, job.study, solid)?;
                let own = [job.material()?];
                let loads = under(job, &loads, &job.warmed_mesh(), on, &own)?;
                state_errors(&structure, on, &loads, &states, large, &stopped)?
            }
            Place::Bodies(meshes) => {
                let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
                let from = job.heated_meshes(meshes, watch)?;
                let from: Vec<&Meshed> = from.iter().map(|m| &**m).collect();
                let loads = under(job, &case.loads, &from, on, &job.materials())?;
                state_errors(&case.structure, on, &loads, &states, large, &stopped)?
            }
        };
        let by_stress = job.study.refine.is_some_and(|r| r.by_stress);
        let largest = match by_stress {
            true => v.most(|s| s.von_mises),
            false => v.most(|s| s.displacement),
        };
        Ok(Judged {
            errors,
            // How far the loads came counts too: a part gives way earlier on a
            // finer mesh.
            followed: vec![Followed::itself(largest.value), Followed::itself(v.reached)],
        })
    }
}

/// The states that say how fine the mesh must be: the last one, and the one
/// that moves farthest when that is another.
fn telling<'s>(v: &NonlinearValues, steps: &'s [Step]) -> Vec<State<'s>> {
    let count = v.states.len().min(steps.len());
    let far = |i: &usize| v.states[*i].displacement.value;
    let farthest = (0..count).max_by(|a, b| far(a).total_cmp(&far(b)));
    let last = count.checked_sub(1);
    let other = farthest.filter(|i| Some(*i) != last);
    let of = |i: usize| State {
        times: v.states[i].factor,
        displacement: &steps[i].displacement,
    };
    last.into_iter().chain(other).map(of).collect()
}

/// What is computed, with the items of the analysis it comes from.
struct On<'a> {
    structure: &'a Structure<'a>,
    materials: &'a [Cow<'a, Material>],
    meshes: &'a [&'a Meshed],
    bodies: &'a [ItemId],
    connections: &'a [ItemId],
}

/// Did the run go on from a kept state? Its history begins at the end of a
/// stage then.
fn goes_on(r: &NonlinearResult) -> bool {
    r.history.first().is_some_and(|h| h.at.part == 1.0)
}

/// Computes; a kept state that does not fit is left aside.
fn solved(
    job: &Job,
    on: &On,
    loads: &[Load],
    how: &Nonlinear,
    watch: &mut Watch,
) -> Result<NonlinearResult, AnalysisError> {
    let stages = how.stages.len();
    let mut go_on = |p: &Progress| job.telling.part(p.done(stages), STAGES);
    let mut run = |how: &Nonlinear, watch: &mut Watch| {
        compute_nonlinear_on(on.structure, on.meshes, loads, how, watch, &mut go_on)
    };
    match run(how, &mut *watch) {
        Err(AnalysisError::Condition(why)) if how.from.is_some() => {
            log::warn!(target: "kangal_core::analysis", "a kept state is not used: {why}");
            let anew = Nonlinear {
                from: None,
                ..how.clone()
            };
            run(&anew, &mut *watch)
        }
        other => other,
    }
}

/// Where bodies touch themselves at the end.
fn with_itself(structure: &Structure, own: &[ContactState]) -> Vec<String> {
    let touching = structure.bodies.iter().zip(own).filter(|c| c.1.area > 0.0);
    let said = touching.map(|(body, c)| {
        let force = DVec3::from(c.force).length();
        let area = c.area;
        format!(
            "{} touches itself at the end: {area:.3} mm², which carry {force:.1} N from one side \
             to the other",
            body.name
        )
    });
    said.collect()
}

fn compute(job: &Job, on: &On, loads: &[Load], watch: &mut Watch) -> Outcome {
    let asked::Asked {
        mut how,
        mut notes,
        loading,
        stands,
        ends,
    } = asked::asked(
        job,
        on.structure,
        [on.bodies, on.connections],
        loads.len(),
        on.materials,
    )?;
    if let Some(bent) = loading.bent {
        let (shape, said) = asked::start_shape(bent, on, loads, watch)?;
        how.start_shape = shape;
        notes.push(said);
    }
    if let Some(way) = loading.beyond {
        asked::follow(&mut how, way, on.meshes);
    }
    let mut free = None;
    let mut r = match loading.drawn {
        Some(drawn) => {
            // Another way of the loads has another shape: it begins anew.
            how.from = None;
            let tell = |done| job.telling.part(done, STAGES);
            let mut found = unloaded::found(on, loads, (&how, drawn), tell, watch)?;
            found.result.paused = None;
            let of = (&loading, stands);
            notes.extend(unloaded::notes(on, loads, of, &found, watch)?);
            free = Some((unloaded::values(&found)?, found.away));
            found.result
        }
        None => solved(job, on, loads, &how, watch)?,
    };
    // Where the kept state was not of this model, it began anew.
    let earlier = (job.earlier.as_ref()).filter(|_| how.from.is_some() && goes_on(&r));
    if matches!(r.ending, Ending::Stopped) {
        return Err(AnalysisError::Stopped);
    }
    let last = r.steps.last().ok_or(NONE)?;
    let last_own = last.own.clone();
    notes.extend(values::said_between(last));
    let doubts = last.verdict.doubts.iter().map(ToString::to_string);
    let doubts: Vec<String> = doubts.collect();
    let joined = (on.structure, on.connections);
    let mut fastened = fastener_values(job, joined, &last.joints, &last.fastened);
    for own in &mut fastened {
        own.remarks.push(AT_THE_END.to_owned());
        if turned_far(own) {
            own.remarks.push(HALF_A_TURN.to_owned());
        }
    }
    let of = values::Of {
        asked: &loading,
        creeps: stands,
        ends: &ends,
    };
    let mut values = values::values(&mut r, &of, on);
    values.steps = job
        .study
        .steps_taken()
        .iter()
        .map(|s| s.name.clone())
        .collect();
    notes.extend(values.ended.clone());
    if loading.damped {
        let took = r.history.last().map_or(0.0, |h| 1e-3 * h.drag_work);
        notes.push(format!(
            "weak damping took {took:.3e} J on the way: about what a snap sets free when it takes \
             many steps, and far too little when the part snaps over in one"
        ));
    }
    notes.append(&mut r.notes);
    notes.extend(with_itself(on.structure, &last_own));
    let state = r.paused.take().map(|p| stepped::kept(&p, &ends));
    let state = match state {
        Some(Err(why)) => {
            notes.push(why);
            None
        }
        Some(Ok(state)) => Some(state),
        // None of the new steps was done: that of before still holds.
        None => earlier.map(|e| e.state.clone()),
    };
    notes.extend(doubts);
    let first = r.steps.first().ok_or(NONE)?;
    let elements = first.field.elements;
    let skin = Arc::new(Skin {
        nodes: first.field.nodes.clone(),
        triangles: first.field.skin.clone(),
        parabolic: job.parabolic(),
        faces: Vec::new(),
    });
    let at: Vec<usize> = (r.steps.iter())
        .map(|s| r.history[s.history].at.stage)
        .collect();
    let mut steps = values::fields(r.steps, &values, stands);
    for (step, at) in steps.iter_mut().zip(at) {
        let skins = r.bodies.iter().map(|b| b.skin.clone());
        step.hidden = stepped::hidden(&how.present, &how.stages, at, skins);
    }
    if let Some((shape, away)) = free {
        unloaded::from_drawn(&mut steps, &away);
        values.free = Some(shape);
    }
    if let Some(e) = earlier {
        stepped::behind(e, &mut values, &mut steps);
        notes.push(format!(
            "it went on from the state after step {}, computed before",
            e.state.steps
        ));
    }
    if let Some(last) = steps.last_mut() {
        last.going_on = state;
    }
    Ok(Computed {
        values: Values::Nonlinear(values),
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(on.bodies, &r.bodies),
            joints: fastened,
            notes,
        },
        fields: on_faces(Fields { skin, steps }, on.meshes),
    })
}
