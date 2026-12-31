// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks over Time (docs/design/block-diagrams.md): what it asks for and
//! gives is `kangal_model::analysis::BLOCKS`; it is computed by
//! `kangal-blocks`. A diagram with packed models goes to a process of its
//! own, and only where a person allowed them.

mod outcome;
mod window;

pub(super) use window::{register, WINDOW};

use crate::analysis::{Settings, Study, Values};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_blocks::palette::{wanted, Wanted};
use kangal_blocks::{look, BlockError, GraphDoc, Looked, Task, Times};
use kangal_packed::together::Member;

struct BlocksEngine;

/// The progress of a run counts so many stages.
const STAGES: usize = 20;

fn why(e: BlockError) -> AnalysisError {
    match e {
        BlockError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Condition(e.to_string()),
    }
}

fn task(s: &Settings) -> Task {
    let longest = s.get("longest");
    Task {
        times: Times {
            start: 0.0,
            stop: s.get("time"),
            longest: (longest > 0.0).then_some(longest),
            rel: match s.chosen("accuracy") {
                "quick" => 1e-4,
                "fine" => 1e-8,
                _ => 1e-6,
            },
        },
    }
}

type Opened = (Box<dyn Member>, Vec<usize>, Vec<usize>);

/// Foreign code never runs in the program with the documents.
fn no_models(_: &Wanted) -> Result<Opened, String> {
    Err("a packed model cannot run here".into())
}

impl OnBodies for BlocksEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let refuse = |why: &str| AnalysisError::Condition(why.to_owned());
        let form = job.study.kind.form();
        let form = form.ok_or_else(|| refuse("it is no study of blocks"))?;
        let drawn = job.study.diagram.as_ref();
        let drawn = drawn.ok_or_else(|| refuse("nothing is drawn yet: click Draw Blocks"))?;
        let task = task(&form.settings);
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
        let out = match wanted(&drawn.graph).is_empty() {
            true => look(drawn, &task, &mut no_models, &mut go_on),
            false => apart(drawn, &task, stopped),
        };
        let out = out.map_err(why)?;
        Ok(Computed {
            values: Values::Form(outcome::values(&out)),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}

/// With packed models, in a worker.
#[cfg(not(target_arch = "wasm32"))]
fn apart(drawn: &GraphDoc, task: &Task, stopped: fn() -> bool) -> Result<Looked, BlockError> {
    // Before its file is even looked for: who sent the study named the place.
    if crate::apart::computers::is_for_others() {
        let why = "a packed model is computed on your own computer alone";
        return Err(BlockError::Drawn(why.into()));
    }
    let mut follow = |_: &kangal_simjob::Snapshot| !stopped();
    let launch = kangal_simjob::Launch::usual();
    kangal_blocks::worker::run(drawn, task, launch, &mut follow)
}

#[cfg(target_arch = "wasm32")]
fn apart(drawn: &GraphDoc, task: &Task, stopped: fn() -> bool) -> Result<Looked, BlockError> {
    look(drawn, task, &mut no_models, &mut |_| !stopped())
}
