// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unbalance Response study (docs/design/unbalance-case.md): the shaft of a rotor case
//! driven once a turn by masses off its axis. What it asks for and gives is
//! `kangal_model::analysis::UNBALANCE`.

mod left;
mod outcome;
mod passage;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Load, UNBALANCE};
use crate::analysis_bodies::{taking, Taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use crate::engines::rotor::{
    failed, nearest, per_second, stand, turning_bodies_but, turning_solid, Turning,
};
use crate::engines::{Job, OnMesh, Outcome};
use crate::forms::condensed;
use kangal_analysis::structure::rotor_of;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_rotor::{permitted_offset, Rotor, Unbalance, Whirled};
use outcome::Found;
use passage::Run;

struct UnbalanceEngine;

const NONE: AnalysisError = AnalysisError::BadInput("the settings of the unbalance");
/// Name of the load in files.
const MASS: &str = "unbalance_mass";
/// g·mm in t·mm.
const TONNE: f64 = 1e-6;
/// Halvings of the way to a peak between two speeds.
const ROUNDS: usize = 40;

/// The settings, speeds in rad/s.
struct Asked {
    running: f64,
    most: f64,
    steps: usize,
    /// The free way around the shaft, mm; 0: not said.
    room: f64,
}

impl Asked {
    fn of(job: &Job) -> Result<Asked, AnalysisError> {
        let own = job.study.kind.form().filter(|f| f.of.id == UNBALANCE.id);
        let s = own.ok_or(NONE)?.settings;
        let running = per_second(s.get("running"));
        Ok(Asked {
            running,
            most: per_second(s.get("most")).max(running),
            steps: s.count("steps"),
            room: s.get("room"),
        })
    }

    /// The speeds computed, the running one among them.
    fn speeds(&self) -> Vec<f64> {
        let step = |i: usize| self.most * i as f64 / self.steps as f64;
        let mut out: Vec<f64> = (1..=self.steps).map(step).collect();
        out.push(self.running);
        out.sort_unstable_by(f64::total_cmp);
        out.dedup();
        out
    }
}

/// The masses off the axis at the nearest stations.
fn masses(job: &Job, turning: &Turning, rotor: &Rotor, asked: &Asked) -> Vec<Unbalance> {
    let by_grade = |l: &Load| match l {
        Load::Form(own) => own.of.id == MASS && own.settings.chosen("given") == "grade",
        _ => false,
    };
    let sharing = job.study.loads.iter().filter(|l| by_grade(&l.what));
    // The grade is for the whole rotor; its masses share it.
    let share = rotor.mass().0 / sharing.count().max(1) as f64;
    let of = |(load, along): (&Load, &f64)| {
        let Load::Form(own) = load else { return None };
        if own.of.id != MASS {
            return None;
        }
        let s = own.settings;
        let moment = if by_grade(load) {
            share * permitted_offset(s.get("grade"), asked.running)
        } else {
            s.get("amount") * TONNE
        };
        Some(Unbalance {
            station: nearest(rotor, *along),
            moment,
            angle: s.get("angle"),
        })
    };
    let loads = job.study.loads.iter().map(|l| &l.what);
    loads.zip(&turning.loads).filter_map(of).collect()
}

/// The largest distance of the shaft from its axis.
fn swing(w: &Whirled) -> f64 {
    w.orbits
        .iter()
        .map(|o| o.major)
        .fold(0.0, kangal_field::larger)
}

/// The largest swing next to the largest of `all`, found by thirds between
/// its neighbours: the speeds of a table seldom hit a peak.
fn peak(
    all: &[Whirled],
    at: &dyn Fn(f64) -> Result<Whirled, AnalysisError>,
) -> Result<Whirled, AnalysisError> {
    let most = |a: &usize, b: &usize| swing(&all[*a]).total_cmp(&swing(&all[*b]));
    let i = (0..all.len()).max_by(most).ok_or(NONE)?;
    let last = all.len() - 1;
    let [mut low, mut high] = [all[i.saturating_sub(1)].speed, all[(i + 1).min(last)].speed];
    let mut best = all[i].clone();
    for _ in 0..ROUNDS {
        let third = (high - low) / 3.0;
        let [a, b] = [at(low + third)?, at(high - third)?];
        if swing(&a) >= swing(&b) {
            high = b.speed;
        } else {
            low = a.speed;
        }
        for w in [a, b] {
            if swing(&w) > swing(&best) {
                best = w;
            }
        }
    }
    Ok(best)
}

fn compute(job: &Job, turning: &Turning, meshed: &[&Meshed], watch: &mut Watch) -> Outcome {
    let asked = Asked::of(job)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let mut model = rotor_of(&turning.structure, meshed, &turning.plan)?;
    stand(job, turning, &mut model)?;
    let mut masses = masses(job, turning, &model.rotor, &asked);
    masses.extend(left::behind(job, turning, &model.rotor)?);
    let stopped = watch.stopped;
    let over = |speeds: &[f64]| {
        let all = (model.rotor).unbalance(speeds, &masses, &|| stopped());
        all.map_err(failed)
    };
    let at = |speed: f64| over(&[speed])?.pop().ok_or(NONE);
    let all = over(&asked.speeds())?;
    // Without damping a peak has no end, and looking for it finds none.
    let mut points = model.rotor.bearings.iter().flat_map(|b| &b.points);
    let damped = points.any(|p| p.damping[0][0] > 0.0 || p.damping[1][1] > 0.0);
    let worst = if damped { Some(peak(&all, &at)?) } else { None };
    let names = outcome::names(job);
    let run = Run::of(job, turning, &model.rotor, &masses, names, stopped)?;
    let found = Found {
        turning,
        run,
        running: at(asked.running)?,
        asked,
        mass: model.rotor.mass().0,
        masses,
        model,
        all,
        worst,
    };
    Ok(found.computed(job, meshed))
}

impl OnMesh for UnbalanceEngine {
    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        condensed::beside(job)?;
        compute(job, &turning_solid(job, solid)?, &[meshed], watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let mut beside = left::beside(job);
        beside.extend(condensed::beside(job)?);
        let turning = turning_bodies_but(job, &beside)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on = taking(job.a, job.source);
        let turns = |t: &Taking| !beside.contains(&t.entry.id);
        let own = made.iter().zip(&on).filter(|m| turns(m.1));
        let meshed: Vec<&Meshed> = own.map(|m| &**m.0).collect();
        compute(job, &turning, &meshed, watch)
    }
}
