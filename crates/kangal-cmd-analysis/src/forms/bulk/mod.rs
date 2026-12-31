// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bulk Flow study (docs/design/grains-and-free-surfaces.md): grains on the
//! parts of the analysis. What it asks for and gives is
//! `kangal_model::analysis::BULK_FLOW`; `kangal-particles` follows the grains.

mod asked;
mod deep;
mod deep_words;
mod outcome;
mod told;
mod window;

pub(super) use window::WINDOW;

use super::particles::{go_on, refuse, told as costs, why, STAGES};
use crate::analysis::{Settings, Study};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use asked::Asked;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_particles::grains::{self, Fit, Heaped, Outcome as Ran, FRICTION, ROLLING};
use kangal_particles::worn_down;

struct BulkEngine;

impl OnBodies for BulkEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn foretold(&self, job: &Job, bodies: &[BodyOf]) -> Option<String> {
        let asked = Asked::of(job, bodies).ok()?;
        Some(asked.cost().told("grains"))
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let mut asked = Asked::of(job, bodies)?;
        let cost = asked.cost();
        if cost.bytes > costs::MOST_BYTES {
            return refuse(format!(
                "it is too much to compute: {}. Take larger grains",
                cost.told("grains")
            ));
        }
        let stopped = watch.stopped;
        let rounds = asked.rounds();
        // The nine small heaps count as one more run.
        let runs = rounds + usize::from(asked.given.get("heap") > 0.0);
        let told = |k: usize, part: f64| go_on(job, stopped, (k as f64 + part) / runs as f64);
        let mut found = Found {
            rounds,
            least: asked.least(),
            worn: asked
                .study
                .walls
                .iter()
                .map(|w| vec![0.0; w.triangles.len()])
                .collect(),
            ..Found::default()
        };
        for round in 0.. {
            let mut now = |now: &grains::Now| told(round, now.part);
            let ran = grains::run(&asked.study, &asked.settings, &mut now).map_err(why)?;
            let depth = worn(&asked, &ran, rounds);
            for (sum, own) in found.worn.iter_mut().zip(&depth) {
                sum.iter_mut().zip(own).for_each(|(s, d)| *s += d);
            }
            if round + 1 < rounds {
                for (wall, own) in asked.study.walls.iter_mut().zip(&depth) {
                    *wall = worn_down(wall, own);
                }
                asked.scene.walls.clone_from(&asked.study.walls);
                let deepest = found.worn.iter().flatten().copied();
                found.moved = deepest.fold(0.0, kangal_field::larger);
                continue;
            }
            if runs > rounds {
                found.heap = heap(&asked, &mut |part| told(rounds, part))?;
            }
            return Ok(outcome::computed(&asked, &ran, &found, bodies));
        }
        unreachable!("the last round gives the result")
    }
}

/// What was found beside the last run.
#[derive(Default)]
struct Found {
    rounds: usize,
    /// The radius of the smallest grain, m.
    least: f64,
    /// m, by wall and triangle, over all rounds.
    worn: Vec<Vec<f64>>,
    /// How far the walls went back at most, m.
    moved: f64,
    heap: Option<Fit>,
}

/// m³ by N·m of 1 mm³ by N·m.
const MM3: f64 = 1e-9;

/// What a round takes off each triangle, m: the hours typed are shared out
/// among the rounds.
fn worn(asked: &Asked, ran: &Ran, rounds: usize) -> Vec<Vec<f64>> {
    let s: &Settings = &asked.given;
    let rate = s.get("wear_rate") * MM3;
    let time = s.get("hours") * 3600.0 / rounds as f64;
    let of = |m: &kangal_particles::Scores| {
        let measured = (m.to - m.from).max(f64::MIN_POSITIVE);
        let depth = |t: usize| m.worn(t, rate) * time / measured;
        (0..m.triangles.len()).map(depth).collect()
    };
    ran.mean.iter().map(of).collect()
}

/// Nine small heaps of balls as large and as stiff as the grains, and the
/// plane through their slopes.
fn heap(asked: &Asked, go: &mut dyn FnMut(f64) -> bool) -> Result<Option<Fit>, AnalysisError> {
    let of = Heaped {
        stuff: asked.study.stuffs[0].clone(),
        rub: asked.study.rubs[0][0],
        size: 2.0 * asked.least(),
        gravity: asked.scene.gravity.length(),
    };
    if of.gravity <= 0.0 {
        return refuse("without weight no heap stands");
    }
    let mut points = Vec::new();
    for friction in FRICTION {
        for rolling in ROLLING {
            let done = points.len() as f64;
            let mut now = |now: &grains::Now| go((done + now.part) / 9.0);
            let slope = grains::heaped(&of, friction, rolling, &mut now).map_err(why)?;
            points.push([friction, rolling, slope]);
        }
    }
    Ok(grains::fitted(&points))
}
