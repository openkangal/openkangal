// SPDX-License-Identifier: AGPL-3.0-or-later
//! Squeal study (docs/design/response-by-modes.md, "Squeal"): pads on a disc and
//! whatever else is pressed on something that turns. What it asks for and gives is
//! `kangal_model::analysis::SQUEAL`.

mod help;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Item, Load as Kept, Settings, Study, SQUEAL};
use crate::analysis_bodies::{face_among, taking, Taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::per_second;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::turning_axis::line;
use crate::engines::{on_faces, Job, OnMesh, Outcome};
use glam::DVec3;
use kangal_analysis::structure::{self, BodyFace, Load, SquealCase};
use kangal_analysis::{AnalysisError, Meshed, Watch};

struct SquealEngine;

/// For each mm/s from each m/s.
const PER_MM: f64 = 1e-3;

fn refuse(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

const TWO_BODIES: &str = "friction needs two bodies: add what is pressed on to the analysis as a \
                          body of its own beside the one that turns";

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().filter(|f| f.of.id == SQUEAL.id);
    own.map(|f| f.settings)
        .ok_or(AnalysisError::BadInput("the settings of the squeal"))
}

fn turning_body(study: &Study) -> Result<(&Item<Kept>, Settings), AnalysisError> {
    let id = SQUEAL.loads[0].id;
    let all: Vec<_> = study.loads.iter().filter(|l| l.what.is_form(id)).collect();
    match all.as_slice() {
        [one] => match one.what {
            Kept::Form(f) => Ok((one, f.settings)),
            _ => Err(AnalysisError::BadInput("the turning body")),
        },
        _ => Err(refuse(format!(
            "{} needs one Turning Body, not {}: pick a face of each body that turns in one",
            study.name,
            all.len()
        ))),
    }
}

/// What turns, about which line, and how fast.
struct Turning {
    bodies: Vec<usize>,
    point: DVec3,
    direction: DVec3,
    speed: f64,
}

impl Turning {
    fn of(job: &Job, on: &[Taking]) -> Result<Turning, AnalysisError> {
        let (own, settings) = turning_body(job.study)?;
        let supports = job.a.with_groups(&own.supports, &own.groups);
        let faces = supports.iter().filter_map(|s| face_among(on, s));
        let faces: Vec<BodyFace> = faces.map(|(body, face)| BodyFace { body, face }).collect();
        let mut bodies: Vec<usize> = faces.iter().map(|f| f.body).collect();
        bodies.sort_unstable();
        bodies.dedup();
        let shapes: Vec<&Shape> = on.iter().map(|t| t.solid).collect();
        let (point, direction) = line(&own.name, &settings, &shapes, &faces)?;
        Ok(Turning {
            bodies,
            point,
            direction,
            speed: per_second(settings.get("speed")),
        })
    }
}

/// The frictions looked at, rising.
fn frictions(asked: &Settings) -> Result<Vec<f64>, AnalysisError> {
    let (steps, to) = (asked.count("steps"), asked.get("to"));
    if steps == 1 {
        return Ok(vec![to]);
    }
    let from = asked.get("from");
    if from >= to {
        return Err(refuse(
            "the friction goes up from the first value to the last: make the last one larger",
        ));
    }
    let at = |i: usize| from + (to - from) * i as f64 / (steps - 1) as f64;
    Ok((0..steps).map(at).collect())
}

/// How often the way to the limit is halved.
fn narrowed(asked: &Settings) -> usize {
    match asked.count("steps") {
        1 => 0,
        _ => asked.count("narrowed"),
    }
}

impl OnMesh for SquealEngine {
    fn stages(&self, study: &Study) -> usize {
        settings(study).map_or(1, |s| s.count("steps") + narrowed(&s))
    }

    fn refusal(&self, _job: &Job, _solid: &Shape) -> Option<AnalysisError> {
        Some(refuse(TWO_BODIES))
    }

    fn on_solid(&self, _: &Job, _: &Shape, _: &Meshed, _: &mut Watch) -> Outcome {
        Err(refuse(TWO_BODIES))
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let asked = settings(job.study)?;
        let frictions = frictions(&asked)?;
        let on = taking(job.a, job.source);
        let turning = Turning::of(job, &on)?;
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        // The turning body loads nothing itself: the study turns it.
        let idle = |l: &Load| matches!(l, Load::Gravity { pull } if pull.length() == 0.0);
        let loads: Vec<Load> = case.loads.into_iter().filter(|l| !idle(l)).collect();
        structure::check_structure(&case.structure, &loads)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let own = SquealCase {
            loads: &loads,
            turning: turning.bodies,
            point: turning.point,
            direction: turning.direction,
            speed: turning.speed,
            frictions,
            falls: PER_MM * asked.get("falls"),
            narrowed: narrowed(&asked),
            damping: 0.01 * asked.get("damping"),
            dampers: &case.dampers,
            highest: asked.get("highest"),
            most: asked.count("motions"),
        };
        let found = structure::compute_squeal_on(&case.structure, &meshed, &own, watch)?;
        let mut out = outcome::computed(job, found, &case.bodies);
        out.fields = on_faces(out.fields, &meshed);
        Ok(out)
    }
}
