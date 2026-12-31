// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cavitation study (docs/design/flow-two-fluids.md): a liquid through a part, and the vapour
//! where its pressure falls too low. What it asks for and gives is
//! `kangal_model::analysis::CAVITATION`; `kangal_analysis::flow::compute_cavity` computes it.

mod asked;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::particles::{go_on, STAGES};
use crate::analysis::Study;
use crate::engines::{unused_sizes, BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::flow::compute_cavity;
use kangal_analysis::Watch;

struct CavityEngine;

impl OnBodies for CavityEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = asked::of(job, bodies)?;
        let stopped = watch.stopped;
        let ran = compute_cavity(&asked.case, &asked.vapour, watch, &mut |part| {
            go_on(job, stopped, part)
        })?;
        let mut out = outcome::computed(&asked, ran, bodies);
        out.parts.notes.extend(unused_sizes(job));
        Ok(out)
    }
}
