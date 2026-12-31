// SPDX-License-Identifier: AGPL-3.0-or-later
//! The step of an Artisan feature (docs/design/artisan-core.md §11): its
//! graph runs as part of the feature, so a result that is kept spares it.

use super::Build;
use crate::artisan::{self, Artisan, Ready, Results};
use crate::artisan_texture;
use crate::body::{Body, Detail, Failure};
use crate::doc::{Document, FeatureId};
use crate::update::{Step, UpdateCache};
use kangal_kernel::brep::Solid;
use std::cell::RefCell;
use std::sync::Arc;

/// The graph of the feature being updated.
pub(super) struct GraphStep<'a> {
    doc: &'a Document,
    id: FeatureId,
    artisan: &'a Artisan,
    ready: Ready,
    /// Why a run gave nothing: it was stopped.
    why: RefCell<Option<String>>,
}

/// What the graph gave the part, as the result of a feature.
fn given(id: FeatureId, r: &Results) -> Step {
    match artisan_texture::made(id, r) {
        // Its shape is its mesh.
        Some(Ok((made, note))) => Step::Geometry(
            Ok(Arc::new(Body::new(Solid::default(), Vec::new()))),
            note,
            None,
            Some(Arc::new(made)),
        ),
        Some(Err(e)) => Step::Geometry(Err(e), None, None, None),
        None => Step::Geometry(artisan::body(id, r).map(Arc::new), None, None, None),
    }
}

impl<'a> GraphStep<'a> {
    pub fn new(doc: &'a Document, id: FeatureId, artisan: &'a Artisan, ready: Ready) -> Self {
        GraphStep {
            doc,
            id,
            artisan,
            ready,
            why: RefCell::default(),
        }
    }

    /// Runs the graph; `None` when it was stopped ([`Self::say_why`]).
    pub fn run(&self) -> Option<Step> {
        let results = self.ready.run(self.doc, self.id, self.artisan);
        if results.stamp.is_none() {
            *self.why.borrow_mut() = results.error;
            return None;
        }
        let given = Box::new(given(self.id, &results));
        Some(Step::Graph {
            results: Arc::new(results.without_geometry()),
            given,
        })
    }

    /// After a run that was stopped: the feature keeps the result it had and
    /// waits for Update. After Cancel so do those behind it; a graph that had
    /// its time says so.
    pub fn say_why(&self, out: &mut Build, cache: &mut UpdateCache) {
        let Some(why) = self.why.take() else {
            return;
        };
        if why == artisan::INTERRUPTED {
            crate::progress::stopped_inside();
            cache.stop();
            return;
        }
        out.timed_out = true;
        let detail = Some(Detail::raw(why));
        let key = "err_artisan";
        out.fail(self.id, Failure { key, detail });
    }

    /// What `step`, the feature's result, gave the part; what the graph
    /// published goes into `out`.
    pub fn take(self, step: Step, out: &mut Build) -> Step {
        let (results, given) = match step {
            Step::Graph { results, given } => (results, *given),
            // Something it reads is gone: its numbers are there still.
            other => {
                let results = self.ready.run(self.doc, self.id, self.artisan);
                if results.stamp.is_none() {
                    return other;
                }
                (Arc::new(results.without_geometry()), other)
            }
        };
        // A file holds neither the geometry that is read nor what the graph
        // was run with; the result stands for both as they are here.
        let results = if results.stamp.is_none() {
            Arc::new(Results {
                stamp: Some(artisan::stamp(self.doc, self.id, self.artisan)),
                inputs: self.ready.inputs,
                ..(*results).clone()
            })
        } else {
            results
        };
        out.artisan.push((self.id, results));
        given
    }
}
