// SPDX-License-Identifier: AGPL-3.0-or-later
//! Floating study (docs/design/floating.md): the parts of the analysis as a craft in still
//! water. What it asks for and gives is `kangal_model::analysis::FLOATING`; the sums are in
//! `kangal-float`.

mod aboard;
mod heel;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::particles::refuse;
use super::sought::settings;
use crate::analysis::FLOATING;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use aboard::Aboard;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_float::FloatError;
use outcome::Found;

struct FloatEngine;

/// Why `kangal-float` gives no answer, in words.
fn told(e: FloatError) -> AnalysisError {
    let why = match e {
        FloatError::Open => "a skin has a hole, so water would come in: heal the body first",
        FloatError::Sinks => {
            "it weighs more than the water it drives away and sinks. Of a hull drawn as a wall \
             only the wall counts: draw a body that fills it up to the deck and make it a Body \
             Aboard that keeps water out"
        }
        FloatError::BadInput => "a mass, a density or how full a tank is makes no sense",
        FloatError::NoRest => "no place at which it rests was found",
    };
    AnalysisError::Condition(why.into())
}

impl OnBodies for FloatEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = settings(job, &FLOATING)?;
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let aboard = Aboard::of(job, bodies, &asked)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let first = aboard.craft.rest(aboard.up).map_err(told)?;
        let rest = match first.stands() {
            true => first,
            false => aboard.craft.settles(aboard.up).map_err(told)?,
        };
        let sides = heel::sides(&aboard, &asked, &watch.stopped)?;
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let found = Found {
            aboard: &aboard,
            tips: !first.stands(),
            rest,
            sides,
        };
        found.computed(bodies)
    }
}
