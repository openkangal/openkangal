// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Machine study (docs/design/machines.md): what the settings, the
//! materials and the loads say, as a case of `kangal_analysis::machine`. What it
//! asks for and gives is `kangal_model::analysis::MACHINE`.

pub(super) mod asked;
mod help;
mod more;
pub(super) mod outcome;
mod window;
mod words;

pub(super) use window::WINDOW;

use crate::analysis::{Study, MACHINE};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::machine::compute_machine;
use kangal_analysis::{AnalysisError, Watch};

struct MachineEngine;

impl OnBodies for MachineEngine {
    fn stages(&self, study: &Study) -> usize {
        // The mesh, the turning rotor and the end; for the whole range one for
        // each current.
        let form = study.kind.form().filter(|f| f.of.id == MACHINE.id);
        3 + if form.is_some_and(|f| f.settings.is_on("range")) {
            29
        } else {
            0
        }
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == MACHINE.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the machine"))?;
        let asked = asked::Asked::of(job, bodies, &own.settings)?;
        let found = compute_machine(&asked.case, watch)?;
        Ok(outcome::computed(found, &asked))
    }
}
