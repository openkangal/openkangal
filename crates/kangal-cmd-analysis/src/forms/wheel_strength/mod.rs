// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Strength study (docs/design/wheel-strength.md): a wheel of equal
//! sectors under loads on some of them, or under loads alike on all with the
//! factor at which it buckles. What it asks for and gives is
//! `kangal_model::analysis::WHEEL_STRENGTH`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Study, WHEEL_STRENGTH};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::per_second;
use crate::build::Shape;
use crate::engines::{least_reserve, on_faces, Job, OnMesh, Outcome};
use crate::forms::sector::{refusal, Around, SectorCase};
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::structure::{
    compute_wheel_buckling_on, compute_wheel_loads_on, compute_wheel_on, Load, UnlikeLoads,
    WheelPlan,
};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use outcome::{Answer, Found};
use std::borrow::Cow;
use std::f64::consts::TAU;

struct StrengthEngine;

/// The sectors drawn when the loads are not alike.
const SHOWN: usize = 24;

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().filter(|f| f.of.id == WHEEL_STRENGTH.id);
    own.map(|f| f.settings)
        .ok_or(AnalysisError::BadInput("the settings of the wheel"))
}

/// How many times of the loads on faces each sector carries; `None`: all the
/// same.
fn parts(s: &Settings) -> Result<Option<Vec<f64>>, AnalysisError> {
    let sectors = s.count("sectors");
    let refuse = |why: String| Err(AnalysisError::Condition(why));
    let on = |is: &dyn Fn(usize) -> bool| -> Vec<f64> {
        (0..sectors).map(|j| f64::from(u8::from(is(j)))).collect()
    };
    Ok(match s.chosen("acts") {
        "one" => Some(on(&|j| j == 0)),
        "each" => {
            let each = s.count("each");
            if sectors % each != 0 {
                return refuse(format!(
                    "the loads cannot stand evenly on every {each}. of {sectors} sectors: \
                     {sectors} is no multiple of {each}"
                ));
            }
            Some(on(&|j| j % each == 0))
        }
        "wave" => {
            let waves = s.count("load_waves");
            if 2 * waves > sectors {
                return refuse(format!(
                    "a wheel of {sectors} sectors has no more than {} waves around it",
                    sectors / 2
                ));
            }
            let at = |j: usize| (TAU * (waves * j % sectors) as f64 / sectors as f64).cos();
            Some((0..sectors).map(at).collect())
        }
        _ => None,
    })
}

/// The numbers of waves buckling is looked for with; none when it is not.
fn waves(s: &Settings) -> Vec<usize> {
    if s.chosen("acts") != "all" || s.count("factors") == 0 {
        return Vec::new();
    }
    // A wheel has no finer waves than half its sectors.
    (0..=s.count("waves").min(s.count("sectors") / 2)).collect()
}

fn answer(
    job: &Job,
    s: &Settings,
    case: &SectorCase,
    meshed: &Meshed,
    watch: &mut Watch,
) -> Result<Answer, AnalysisError> {
    let around = Around::of(s);
    let [low, high] = case.sides(job, around)?;
    let mut plan = WheelPlan {
        point: DVec3::ZERO,
        direction: around.axis,
        sectors: around.sectors,
        low,
        high,
        speed: per_second(s.get("speed")),
        loads: case.loads.clone(),
    };
    if let Some(parts) = parts(s)? {
        let on_faces = |l: &Load| matches!(l, Load::Faces { .. });
        let (own, alike): (Vec<_>, Vec<_>) = plan.loads.into_iter().partition(on_faces);
        plan.loads = alike;
        let unlike = [UnlikeLoads { loads: own, parts }];
        let structure = &case.structure;
        let own = compute_wheel_loads_on(structure, meshed, &plan, &unlike, SHOWN, watch)?;
        return Ok(Answer::Unlike(own));
    }
    let state = compute_wheel_on(&case.structure, meshed, &plan, watch)?;
    let waves = waves(s);
    if waves.is_empty() {
        return Ok(Answer::Alike(state, None));
    }
    let buckles = compute_wheel_buckling_on(
        &case.structure,
        meshed,
        &plan,
        &state,
        &waves,
        s.count("factors"),
        s.is_on("turns"),
        watch,
    )?;
    Ok(Answer::Alike(state, Some(buckles)))
}

/// Everything after the case is made and its material placed.
fn finish(
    job: &Job,
    case: &SectorCase,
    materials: &[Cow<Material>],
    meshed: &Meshed,
    watch: &mut Watch,
) -> Outcome {
    let s = settings(job.study)?;
    let answer = answer(job, &s, case, meshed, watch)?;
    let mut safety: Option<f64> = None;
    for (von_mises, stress) in answer.stresses() {
        let own = job.reserve(&case.structure, materials, &[meshed], (von_mises, stress))?;
        let own = own.as_deref().and_then(least_reserve);
        safety = safety.into_iter().chain(own).reduce(f64::min);
    }
    let found = Found {
        sectors: s.count("sectors"),
        turns: s.get("speed") > 0.0,
        waves: waves(&s),
        answer,
        safety,
        without_strength: (materials.iter())
            .filter(|m| m.yield_strength <= 0.0)
            .map(|m| m.name.clone())
            .collect(),
    };
    let mut out = found.computed(job, meshed, &case.bodies);
    out.fields = on_faces(out.fields, &[meshed]);
    Ok(out)
}

impl OnMesh for StrengthEngine {
    fn stages(&self, study: &Study) -> usize {
        settings(study).map_or(1, |s| 1 + waves(&s).len())
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        let s = settings(job.study).ok()?;
        parts(&s)
            .err()
            .or_else(|| refusal(job, solid, Around::of(&s)))
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let mut case = SectorCase::of_solid(job, solid)?;
        let materials = [job.material()?];
        job.place(
            &mut case.structure,
            &job.warmed_from(),
            &materials,
            &mut Vec::new(),
        )?;
        finish(job, &case, &materials, meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let mut case = SectorCase::of_bodies(job, meshes)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let from = job.heated_meshes(meshes, watch)?;
        let materials = job.materials();
        job.place(&mut case.structure, &from, &materials, &mut Vec::new())?;
        finish(job, &case, &materials, &made[0], watch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn set(all: &[(&str, f64)]) -> Settings {
        let usual = Filled::usual(&WHEEL_STRENGTH);
        let with = all.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        with.settings
    }

    #[test]
    fn loads_stand_on_the_sectors_that_were_asked_for() {
        let of = |all: &[(&str, f64)]| parts(&set(all)).unwrap();
        assert_eq!(of(&[("sectors", 4.0)]), None);
        let one = of(&[("sectors", 4.0), ("acts", 1.0)]).unwrap();
        assert_eq!(one, [1.0, 0.0, 0.0, 0.0]);
        let each = of(&[("sectors", 4.0), ("acts", 2.0), ("each", 2.0)]).unwrap();
        assert_eq!(each, [1.0, 0.0, 1.0, 0.0]);
        let wave = of(&[("sectors", 4.0), ("acts", 3.0), ("load_waves", 1.0)]).unwrap();
        for (got, want) in wave.iter().zip([1.0, 0.0, -1.0, 0.0]) {
            assert!((got - want).abs() < 1e-12);
        }
        for wrong in [
            [("sectors", 5.0), ("acts", 2.0), ("each", 2.0)],
            [("sectors", 5.0), ("acts", 3.0), ("load_waves", 3.0)],
        ] {
            assert!(parts(&set(&wrong)).is_err());
        }
    }

    #[test]
    fn buckling_is_looked_for_up_to_half_the_sectors() {
        let some = [("sectors", 5.0), ("factors", 1.0)];
        assert_eq!(waves(&set(&some)), [0, 1, 2]);
        assert!(waves(&set(&[("sectors", 5.0)])).is_empty());
        assert!(waves(&set(&[("factors", 1.0), ("acts", 1.0)])).is_empty());
    }
}
