// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Response study (docs/design/wheel-response.md): the forced answer of
//! a part of equal sectors to loads that stand around it. What it asks for
//! and gives is `kangal_model::analysis::WHEEL_RESPONSE`.

mod endurance;
mod outcome;
mod stream;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Study, WHEEL_RESPONSE};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::per_second;
use crate::build::Shape;
use crate::engines::{on_faces, Job, OnMesh, Outcome};
use crate::forms::sector::{refusal, Around, SectorCase};
use endurance::Endures;
use glam::DVec3;
use kangal_analysis::structure::wheel_response::{
    compute_wheel_response_on, Acts, Deviations, ResponsePlan, RoundLoad,
};
use kangal_analysis::structure::WheelPlan;
use kangal_analysis::{AnalysisError, Meshed, Watch};
use outcome::Found;

struct ResponseEngine;

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().filter(|f| f.of.id == WHEEL_RESPONSE.id);
    own.map(|f| f.settings)
        .ok_or(AnalysisError::BadInput("the settings of the wheel"))
}

/// The speeds computed, 1/min, the slowest and the fastest among them.
fn speeds(s: &Settings) -> Result<Vec<f64>, AnalysisError> {
    let [slow, fast] = [s.get("slowest"), s.get("fastest")];
    if slow >= fast {
        let why = "the fastest speed must be above the slowest one";
        return Err(AnalysisError::Condition(why.into()));
    }
    let last = s.count("speeds") - 1;
    let at = |i: usize| slow + (fast - slow) * i as f64 / last as f64;
    Ok((0..=last).map(at).collect())
}

/// The settings of the loads `id` of the study with their faces.
fn round_loads(job: &Job, case: &SectorCase) -> Vec<RoundLoad> {
    let own = job.study.loads.iter().filter_map(|l| {
        let crate::analysis::Load::Form(f) = &l.what else {
            return None;
        };
        (f.of.id == WHEEL_RESPONSE.loads[0].id).then_some((l, f.settings))
    });
    own.map(|(l, s)| {
        let each = |m: i32| s.get("pressure") * s.get("kept").powi(m);
        RoundLoad {
            faces: case.faces(job, l),
            acts: match s.chosen("acts") {
                "along" => Acts::Along,
                "around" => Acts::Around,
                _ => Acts::Into,
            },
            count: s.count("count"),
            amplitudes: (0..s.count("harmonics") as i32).map(each).collect(),
        }
    })
    .collect()
}

/// The deviations the study says, parts of the frequency.
fn deviations(study: &Study, s: &Settings) -> Result<Deviations, AnalysisError> {
    let sectors = s.count("sectors");
    let mut given = vec![0.0; sectors];
    for l in &study.loads {
        let crate::analysis::Load::Form(f) = &l.what else {
            continue;
        };
        if f.of.id != WHEEL_RESPONSE.loads[1].id {
            continue;
        }
        let which = f.settings.count("sector");
        let own = given.get_mut(which - 1).ok_or_else(|| {
            AnalysisError::Condition(format!(
                "{}: there is no sector {which}, the wheel has {sectors}",
                l.name
            ))
        })?;
        *own += 0.01 * f.settings.get("off");
    }
    Ok(Deviations {
        given,
        spread: 0.01 * s.get("spread"),
        wheels: s.count("wheels"),
    })
}

fn plan(job: &Job, s: &Settings, case: &SectorCase) -> Result<ResponsePlan, AnalysisError> {
    let around = Around::of(s);
    let [low, high] = case.sides(job, around)?;
    Ok(ResponsePlan {
        wheel: WheelPlan {
            point: DVec3::ZERO,
            direction: around.axis,
            sectors: around.sectors,
            low,
            high,
            speed: 0.0,
            loads: case.loads.clone(),
        },
        speeds: speeds(s)?.into_iter().map(per_second).collect(),
        modes: s.count("modes"),
        around: round_loads(job, case),
        damping: 0.01 * s.get("damping"),
        by_wave: stream::by_wave(job.study, s)?,
        stream: stream::stream(job, s, case)?,
        deviations: deviations(job.study, s)?,
        at_most: s.count("shown"),
    })
}

fn compute(job: &Job, case: &SectorCase, meshed: &Meshed, watch: &mut Watch) -> Outcome {
    let s = settings(job.study)?;
    let plan = plan(job, &s, case)?;
    let answer = compute_wheel_response_on(&case.structure, meshed, &plan, watch)?;
    let found = Found {
        endures: Endures::of(job, &s)?,
        plan: &plan,
        answer,
    };
    let mut out = found.computed(job, meshed, &case.bodies);
    out.fields = on_faces(out.fields, &[meshed]);
    Ok(out)
}

impl OnMesh for ResponseEngine {
    fn stages(&self, study: &Study) -> usize {
        settings(study).map_or(1, |s| s.count("speeds") + 1)
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        let s = settings(job.study).ok()?;
        let wrong = speeds(&s).err();
        let wrong = wrong.or_else(|| deviations(job.study, &s).err());
        let wrong = wrong.or_else(|| stream::by_wave(job.study, &s).err());
        wrong.or_else(|| refusal(job, solid, Around::of(&s)))
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        compute(job, &SectorCase::of_solid(job, solid)?, meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let case = SectorCase::of_bodies(job, meshes)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        compute(job, &case, &made[0], watch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn the_speeds_go_from_the_slowest_to_the_fastest() {
        let usual = Filled::usual(&WHEEL_RESPONSE);
        let own = usual.with("slowest", 4000.0).unwrap();
        let of = |f: &Filled<_>| speeds(&f.settings);
        assert_eq!(of(&own).unwrap(), [4000.0, 6000.0, 8000.0, 10_000.0]);
        let wrong = own.with("fastest", 4000.0).unwrap();
        assert!(of(&wrong).is_err());
    }
}
