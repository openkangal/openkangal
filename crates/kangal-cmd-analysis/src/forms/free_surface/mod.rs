// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free Surface study (docs/design/flow-two-fluids.md): a liquid and the gas above it in the
//! parts of the analysis. What it asks for and gives is `kangal_model::analysis::FREE_SURFACE`;
//! `kangal_analysis::flow::compute_free` follows the two fluids.

mod asked;
mod outcome;
mod seen;
mod window;

pub(super) use window::WINDOW;

use super::particles::told::{Cost, MOST_BYTES};
use super::particles::{go_on, refuse, STAGES};
use crate::analysis::Study;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::flow::{compute_free, free_cost, FreeCase};
use kangal_analysis::{AnalysisError, Watch};

/// Seconds for a cell in a step, on a computer of eight threads.
const PER_CELL: f64 = 2e-6;

struct FreeEngine;

fn cost(case: &FreeCase) -> Result<Cost, AnalysisError> {
    let c = free_cost(case)?;
    let steps = c.steps.max(1.0);
    Ok(Cost {
        count: c.cells,
        steps,
        step: case.time / steps,
        bytes: c.bytes,
        seconds: steps * c.cells as f64 * PER_CELL,
    })
}

impl OnBodies for FreeEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn foretold(&self, job: &Job, bodies: &[BodyOf]) -> Option<String> {
        let asked = asked::of(job, bodies).ok()?;
        Some(cost(&asked.case).ok()?.told("cells"))
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = asked::of(job, bodies)?;
        let cost = cost(&asked.case)?;
        if cost.bytes > MOST_BYTES {
            return refuse(format!(
                "it is too much to compute: {}. Take larger cells",
                cost.told("cells")
            ));
        }
        let stopped = watch.stopped;
        let ran = compute_free(&asked.case, watch, &mut |part| go_on(job, stopped, part))?;
        Ok(outcome::computed(&asked, ran, bodies))
    }
}
