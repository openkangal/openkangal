// SPDX-License-Identifier: AGPL-3.0-or-later
//! Splashing study (docs/design/grains-and-free-surfaces.md): a liquid with a
//! free surface on the parts of the analysis. What it asks for and gives is
//! `kangal_model::analysis::SPLASHING`; `kangal-particles` follows the liquid.

mod asked;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::particles::{go_on, refuse, told, why, STAGES};
use crate::analysis::Study;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use asked::Asked;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_particles::liquid;

struct SplashEngine;

impl OnBodies for SplashEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn foretold(&self, job: &Job, bodies: &[BodyOf]) -> Option<String> {
        let asked = Asked::of(job, bodies).ok()?;
        Some(asked.cost().told("parcels of liquid"))
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let asked = Asked::of(job, bodies)?;
        let cost = asked.cost();
        if cost.bytes > told::MOST_BYTES {
            return refuse(format!(
                "it is too much to compute: {}. Take larger parcels",
                cost.told("parcels of liquid")
            ));
        }
        let stopped = watch.stopped;
        let mut told = |now: &liquid::Now| go_on(job, stopped, now.part);
        let ran = liquid::run(&asked.study, &asked.settings, &mut told).map_err(why)?;
        Ok(outcome::computed(&asked, &ran, bodies))
    }
}
