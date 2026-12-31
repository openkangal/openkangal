// SPDX-License-Identifier: AGPL-3.0-or-later
//! The worker's side: the usual run (analysis_run.rs) of the one study, with
//! those that answer it, on what came over the border.

use super::job::{Answer, StudyJob, What};
use crate::analysis_bodies::is_structure;
use crate::analysis_run::{ring_with, Run};
use crate::analysis_source::Sources;
use crate::analysis_state::stamp;
use crate::options::{computing, Options};
use crate::progress;
use kangal_simjob::JobFailure;

fn refused(why: &str) -> JobFailure {
    JobFailure::Refused(why.to_owned())
}

/// Computes the study of `job` with the progress of this thread.
pub(super) fn run(job: StudyJob) -> Result<Answer, JobFailure> {
    let What {
        study: id,
        stamp: wanted,
        options,
    } = job.what;
    #[allow(unused_mut)] // A browser has no limits of its own.
    let mut options = Options::from_json(&options);
    #[cfg(not(target_arch = "wasm32"))]
    super::computers::limit(&mut options);
    computing::apply(&options);
    let source = job.source;
    let a = &job.analysis;
    let study = a.study(id).ok_or_else(|| refused("no such study"))?;
    if stamp(a, study, &source) != wanted {
        return Err(refused("the study is another one on this side"));
    }
    let known: Vec<String> = job.meshes.iter().map(|m| m.0.clone()).collect();
    let mut sources = Sources::default();
    let mut given = Vec::new();
    match is_structure(a) {
        true => sources.body_meshes = job.meshes.into_iter().collect(),
        false => given = job.meshes,
    }
    for (id, meshes) in job.refined {
        let of = job.fed.iter().find(|f| f.0 == id);
        if let Some((_, stamp, _)) = of {
            sources.refined.insert(id, (stamp.clone(), meshes));
        }
    }
    for (id, stamp, fields) in job.fed {
        sources.results.insert(id, (stamp, fields));
    }
    for (id, brought) in job.brought {
        sources.brought.entry(id).or_default().push(brought);
    }
    let mut run = Run::with_meshes(a, &source, &sources, &options, &ring_with(a, study), given);
    progress::begin_work(&source.link.name, "progress_study", run.counted());
    match run.compute_here(study) {
        true => Ok(run.answer(id, &known)),
        false => Err(JobFailure::Stopped),
    }
}
