// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanism study (docs/design/motion.md): a mechanism of the analysed
//! product in motion. What it asks for and gives is
//! `kangal_model::analysis::MECHANISM`; the motion is computed by `kangal-motion`.

mod acting;
mod bent;
mod handed;
mod help;
mod lines;
mod outcome;
mod passed;
mod passed_on;
mod picture;
mod rest;
mod setting;
mod table_force;
mod texts;
mod window;

#[allow(unused_imports)] // until the static case takes them
pub(crate) use handed::{loads_at, Inertia, MovingLoad, MovingLoads, MOVING_LOADS};
pub(super) use window::WINDOW;

use crate::analysis::{Study, Values};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_motion::MotionError;
use outcome::Found;
use picture::Drawn;
use setting::{refuse, Asked};

struct MechanismEngine;

/// Why there is no motion.
fn why(e: MotionError) -> AnalysisError {
    match e {
        MotionError::Stopped => AnalysisError::Stopped,
        e => refuse(e.to_string()),
    }
}

impl OnBodies for MechanismEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = Asked::of(job, bodies)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let stopped = watch.stopped;
        let ran = kangal_motion::run(&asked.model, &asked.run, &mut |_| !stopped()).map_err(why)?;
        let found = Found {
            asked: &asked,
            ran: &ran,
        };
        let (values, notes) = (found.values(), found.notes());
        let drawn = Drawn::of(&asked, bodies);
        let solved = drawn.bodies.clone();
        Ok(Computed {
            values: Values::Form(values),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved,
                joints: Vec::new(),
                notes,
            },
            fields: drawn.fields(&asked, &ran),
        })
    }
}
