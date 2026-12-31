// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lighting study (docs/design/optics.md, "Lighting"): many rays by
//! chance from lamps through the bodies, and what they add up to.

mod outcome;
mod picture;
mod rooms;
mod scene;
mod text;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::asked;
use super::given::{condition, refused};
use crate::analysis::LIGHTING;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use crate::progress;
use glam::DVec3;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_optics::lamp::{look, run, Order, Scene, Source};

struct LightingEngine;

/// Equal parts of a run, whose differences give its errors.
const PARTS: usize = 20;
/// Places along the size of the bodies when nobody says how fine.
const PLACES: f64 = 80.0;
/// A triangle's side is divided into no more than this.
const MOST_CELLS: usize = 40;

/// The axis the angles of the light that leaves count from.
fn axis(chosen: &str, sources: &[Source]) -> DVec3 {
    match chosen {
        "source" => scene::points_to(&sources[0]),
        own => rooms::axis_of(own),
    }
}

impl OnBodies for LightingEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &LIGHTING)?;
        let mut sources = scene::sources(job, bodies)?;
        sources.extend(rooms::skies(job, bodies)?);
        if sources.is_empty() {
            return Err(condition(
                "no Light Source and no Daylight with light stands on a face",
            ));
        }
        let made = scene::bodies(job, bodies, 0.01 * s.get("reflects"))?;
        let scene = Scene::new(&made.bodies, made.gap).map_err(refused)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let eyes = rooms::eyes(job, bodies)?;
        let axis = axis(s.chosen("axis"), &sources);
        let cell = match s.get("cell") {
            own if own > 0.0 => own,
            _ => scene.size() / PLACES,
        };
        let order = Order {
            rays: 1000 * s.count("rays"),
            parts: PARTS,
            seed: s.count("seed") as u64,
            axis,
            side: if axis.x.abs() < 0.9 {
                DVec3::X
            } else {
                DVec3::Y
            },
            cell,
            most_cells: MOST_CELLS,
            ways: s.count("shown"),
            sheets: rooms::sheets(job, bodies)?,
            wanted: 0.01 * s.get("wanted"),
            most_rays: 1000 * s.count("most"),
        };
        let stages = self.stages(job.study);
        let operation = progress::current();
        let telling = &job.telling;
        let told = move |done: f64| {
            let _installed = operation.clone().map(progress::install);
            telling.part(done, stages)
        };
        let lit = run(&scene, &sources, &order, &told).map_err(refused)?;
        let mut seen = Vec::with_capacity(eyes.len());
        for e in &eyes {
            // The rays are done: it is only asked whether to go on.
            let go_on = || told(1.0);
            let own = look(&scene, &sources, &lit, &e.eye, &e.view, order.seed, &go_on);
            seen.push(own.map_err(refused)?);
        }
        let more = outcome::More {
            sources: &sources,
            sheets: &order.sheets,
            seen: eyes.iter().zip(&seen).collect(),
            wanted: order.wanted,
            sun: rooms::sun_height(job, bodies),
        };
        Ok(outcome::computed(job, bodies, made, lit, &more))
    }
}
