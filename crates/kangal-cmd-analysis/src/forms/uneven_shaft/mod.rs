// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft Not Round study (docs/design/uneven-shaft.md): the shaft of a rotor
//! seen from itself, bending more easily one way than the other. What it asks
//! for and gives is `kangal_model::analysis::UNEVEN_SHAFT`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::UNEVEN_SHAFT;
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use crate::engines::rotor::{failed, per_second, turning_bodies_but, turning_solid, Turning};
use crate::engines::{Job, OnMesh, Outcome};
use kangal_analysis::structure::rotor_of;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_rotor::{Sagging, UnevenRotor};
use outcome::Found;

struct UnevenEngine;

/// mm/s² in one m/s².
const MM: f64 = 1000.0;

fn compute(job: &Job, turning: &Turning, meshed: &[&Meshed], watch: &mut Watch) -> Outcome {
    let own = job.study.kind.form().filter(|f| f.of.id == UNEVEN_SHAFT.id);
    let own = own.ok_or(AnalysisError::BadInput("the settings of the shaft"))?;
    let s = own.settings;
    let running = per_second(s.get("running"));
    let most = per_second(s.get("most")).max(running);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let model = rotor_of(&turning.structure, meshed, &turning.plan)?;
    let rotor = UnevenRotor {
        rotor: model.rotor,
        shaft: model.out_of_round,
    };
    let steps = s.count("steps");
    let stopped = watch.stopped;
    let bands = rotor.bands(most, steps, &|| stopped()).map_err(failed)?;
    let pull = MM * s.get("pull");
    // Right on a critical speed there is no answer: the curve has a gap there.
    let sagging = |speed: f64| rotor.sagging(speed, pull).ok();
    let mut speeds: Vec<f64> = (1..=steps)
        .map(|i| most * i as f64 / steps as f64)
        .collect();
    speeds.push(running);
    speeds.sort_unstable_by(f64::total_cmp);
    speeds.dedup();
    let mut growth = Vec::with_capacity(speeds.len());
    let mut under_weight: Vec<Sagging> = Vec::new();
    for &speed in &speeds {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        growth.push([speed, rotor.growth(speed).map_err(failed)?]);
        under_weight.extend(sagging(speed).filter(|_| pull > 0.0));
    }
    let found = Found {
        running,
        running_growth: rotor.growth(running).map_err(failed)?,
        running_sag: sagging(running).filter(|_| pull > 0.0),
        // t to kg.
        mass: MM * rotor.rotor.mass().0,
        off_round: rotor.shaft.iter().map(|o| o.part).fold(0.0, f64::max),
        bands,
        growth,
        under_weight,
        notes: model.notes,
        bodies: &turning.ids,
    };
    Ok(found.computed(job, meshed))
}

impl OnMesh for UnevenEngine {
    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        compute(job, &turning_solid(job, solid)?, &[meshed], watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let turning = turning_bodies_but(job, &[])?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        compute(job, &turning, &meshed, watch)
    }
}
