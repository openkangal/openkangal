// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Vibration study (docs/design/bladed-wheel-case.md): a wheel of equal
//! sectors computed on one of them. What it asks for and gives is
//! `kangal_model::analysis::WHEEL`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Study, WHEEL};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::per_second;
use crate::build::Shape;
use crate::engines::{least_reserve, on_faces, Job, OnMesh, Outcome};
use crate::forms::sector::{refusal, Around, SectorCase};
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::structure::{compute_wheel_modes_on, compute_wheel_on, WheelPlan};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use outcome::{AtSpeed, Found};
use std::borrow::Cow;

struct WheelEngine;

/// The settings with the names the engine works with.
struct Asked {
    sectors: usize,
    axis: DVec3,
    /// 1/min, the last one the running speed.
    speeds: Vec<f64>,
    modes: usize,
    /// The numbers of waves around the wheel looked at.
    waves: Vec<usize>,
    order: usize,
}

impl Asked {
    fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == WHEEL.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the wheel"))?;
        Ok(Asked::read(&own.settings))
    }

    fn around(&self) -> Around {
        Around {
            axis: self.axis,
            sectors: self.sectors,
        }
    }

    fn read(s: &Settings) -> Asked {
        let sectors = s.count("sectors");
        let running = s.get("speed");
        let steps = if running > 0.0 { s.count("speeds") } else { 1 };
        let speeds = match steps {
            1 => vec![running],
            n => (0..n)
                .map(|i| running * i as f64 / (n - 1) as f64)
                .collect(),
        };
        Asked {
            sectors,
            axis: DVec3::AXES[s.count("axis")],
            speeds,
            modes: s.count("modes"),
            // A wheel has no finer waves than half its sectors.
            waves: (0..=s.count("waves").min(sectors / 2)).collect(),
            order: if running > 0.0 { s.count("order") } else { 0 },
        }
    }
}

/// All speeds one after the other; the shapes are those of the last.
fn compute(
    job: &Job,
    asked: &Asked,
    case: &SectorCase,
    meshed: &Meshed,
    watch: &mut Watch,
) -> Result<Vec<AtSpeed>, AnalysisError> {
    let [low, high] = case.sides(job, asked.around())?;
    let mut plan = WheelPlan {
        point: DVec3::ZERO,
        direction: asked.axis,
        sectors: asked.sectors,
        low,
        high,
        speed: 0.0,
        loads: case.loads.clone(),
    };
    let mut out = Vec::new();
    for &speed in &asked.speeds {
        plan.speed = per_second(speed);
        let warm = case.structure.bodies.iter().any(|b| b.by_place.is_some());
        let strained = plan.speed > 0.0 || !plan.loads.is_empty() || warm;
        let state = match strained {
            true => Some(compute_wheel_on(&case.structure, meshed, &plan, watch)?),
            false => None,
        };
        let modes = compute_wheel_modes_on(
            &case.structure,
            meshed,
            &plan,
            state.as_ref(),
            &asked.waves,
            asked.modes,
            watch,
        )?;
        out.push(AtSpeed {
            speed,
            state,
            modes,
        });
    }
    Ok(out)
}

/// The least factor against yielding at the running speed, where the strength
/// follows the temperature of the place.
fn safety(
    job: &Job,
    case: &SectorCase,
    materials: &[Cow<Material>],
    meshed: &Meshed,
    all: &[AtSpeed],
) -> Result<Option<f64>, AnalysisError> {
    let Some(state) = all.last().and_then(|a| a.state.as_ref()) else {
        return Ok(None);
    };
    let own = job.reserve(
        &case.structure,
        materials,
        &[meshed],
        (&state.von_mises, &state.stress),
    )?;
    Ok(own.as_deref().and_then(least_reserve))
}

impl OnMesh for WheelEngine {
    fn stages(&self, study: &Study) -> usize {
        let of = |a: Asked| a.speeds.len() * (1 + a.waves.len());
        Asked::of(study).map_or(1, of)
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        let asked = Asked::of(job.study).ok()?;
        refusal(job, solid, asked.around())
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let asked = Asked::of(job.study)?;
        let mut case = SectorCase::of_solid(job, solid)?;
        job.place(
            &mut case.structure,
            &job.warmed_from(),
            &[job.material()?],
            &mut Vec::new(),
        )?;
        let all = compute(job, &asked, &case, meshed, watch)?;
        let safety = safety(job, &case, &[job.material()?], meshed, &all)?;
        let found = Found {
            asked: &asked,
            all,
            safety,
        };
        let mut out = found.computed(job, meshed, &[]);
        out.fields = on_faces(out.fields, &[meshed]);
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let asked = Asked::of(job.study)?;
        let mut case = SectorCase::of_bodies(job, meshes)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let from = job.heated_meshes(meshes, watch)?;
        job.place(
            &mut case.structure,
            &from,
            &job.materials(),
            &mut Vec::new(),
        )?;
        let meshed: &Meshed = &made[0];
        let all = compute(job, &asked, &case, meshed, watch)?;
        let safety = safety(job, &case, &job.materials(), meshed, &all)?;
        let found = Found {
            asked: &asked,
            all,
            safety,
        };
        let mut out = found.computed(job, meshed, &case.bodies);
        out.fields = on_faces(out.fields, &[meshed]);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn asked(set: &[(&str, f64)]) -> Asked {
        let usual = Filled::usual(&WHEEL);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Asked::read(&all.settings)
    }

    #[test]
    fn speeds_go_from_rest_to_the_running_one() {
        let turning = asked(&[("speed", 9000.0), ("speeds", 4.0), ("order", 7.0)]);
        assert_eq!(turning.speeds, [0.0, 3000.0, 6000.0, 9000.0]);
        assert_eq!(turning.order, 7);
        let still = asked(&[("speeds", 4.0), ("order", 7.0), ("sectors", 9.0)]);
        assert_eq!((still.speeds, still.order), (vec![0.0], 0));
        assert_eq!(still.waves, [0, 1, 2, 3, 4]);
    }
}
