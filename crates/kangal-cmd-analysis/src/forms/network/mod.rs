// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Network (docs/design/network.md): what it asks for and gives is
//! `kangal_model::analysis::NETWORK`; it is computed by `kangal-network`, with the
//! maps of wheels from `kangal-turbo`.

mod asked;
mod charts;
mod drive;
mod help;
mod help_heat;
mod help_machines;
mod help_plant;
mod hydraulics;
mod icons;
mod icons_plant;
mod links;
mod machines;
mod metal;
mod mixtures;
mod outcome;
mod outcome_heat;
mod outcome_moving;
mod places;
mod plant;
mod pumps;
mod texts;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Study, Values};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use asked::{refuse, Asked};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_network::NetworkError;
use outcome::Found;

struct NetworkEngine;

/// The progress of a run counts so many stages.
const STAGES: usize = 20;

/// Why there is no solution.
fn why(e: NetworkError) -> AnalysisError {
    match e {
        NetworkError::Stopped => AnalysisError::Stopped,
        e => refuse(e.to_string()),
    }
}

impl OnBodies for NetworkEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = Asked::of(job)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let stopped = watch.stopped;
        // Told only when it reads differently: steps can be many and short.
        let mut told = 0;
        let mut go_on = |done: f64| {
            let now = (100.0 * done) as u32;
            if now != told {
                told = now;
                return job.telling.part(done, STAGES) && !stopped();
            }
            !stopped()
        };
        let ran = kangal_network::run(&asked.net, &asked.run, &mut go_on).map_err(why)?;
        let found = Found {
            asked: &asked,
            ran: &ran,
        };
        Ok(Computed {
            values: Values::Form(found.values()),
            // The numbers are all there is: no picture on a body.
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts {
                notes: found.notes(),
                ..Parts::default()
            },
        })
    }
}
