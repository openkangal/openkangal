// SPDX-License-Identifier: AGPL-3.0-or-later
//! Problems that go through a history: the calls of
//! `kangal_analysis::structure::nonlinear`, as `engine.rs` has those of the
//! linear case (docs/design/verification.md).

use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, with_fields, Fields};
use crate::geometry::Part;
use crate::{Run, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_nonlinear, Behaviour, Ending, Nonlinear, NonlinearResult, Stage,
};
use kangal_analysis::structure::Load;
use kangal_analysis::{Action, Hold};
use kangal_kernel::brep::FaceId;

/// One part that may flow or move far.
pub struct History<'a> {
    assembly: Assembly<'a>,
    loads: Vec<Load>,
    pub how: Nonlinear,
}

impl<'a> History<'a> {
    pub fn new(part: &'a Part, size: f64, behaviour: Behaviour) -> History<'a> {
        let mut assembly = Assembly::default();
        assembly.body("Part", part, STEEL, size);
        History {
            assembly,
            loads: Vec::new(),
            how: Nonlinear {
                behaviours: vec![behaviour],
                ..Nonlinear::default()
            },
        }
    }

    pub fn hold(mut self, hold: Hold, faces: &[FaceId]) -> Self {
        let faces = faces.iter().map(|&f| on(0, f)).collect();
        self.assembly.hold(hold, faces);
        self
    }

    pub fn load(mut self, action: Action, face: FaceId) -> Self {
        self.loads.push(Load::Faces {
            action,
            faces: vec![on(0, face)],
        });
        self
    }

    pub fn large(mut self) -> Self {
        self.how.large = true;
        self
    }

    /// The next stage takes everything to `factor`.
    pub fn stage(mut self, name: &str, factor: f64) -> Self {
        let stage = Stage::all(name, self.loads.len(), factor);
        self.how.stages.push(stage);
        self
    }

    /// The history tells where the point at `at` goes.
    pub fn follow(mut self, at: DVec3) -> Self {
        self.how.watched.push((0, at));
        self
    }

    pub fn solve(&self) -> Result<NonlinearResult, VerifyError> {
        Ok(unwatched(|w| {
            compute_nonlinear(&self.assembly.inner, &self.loads, &self.how, w, &mut |_| {
                true
            })
        })?)
    }
}

/// The factor of the loads at which a study ran into its limit; no number
/// when it did not.
pub fn limit_factor(result: &NonlinearResult) -> f64 {
    match (&result.ending, result.history.last()) {
        (Ending::Limit(_), Some(last)) => last.loads[0],
        _ => f64::NAN,
    }
}

/// The fields at the end of stage `stage`.
pub fn fields_after(result: &NonlinearResult, stage: usize) -> Fields {
    with_fields(result.steps[stage].field.clone()).1
}

pub fn run_of(result: &NonlinearResult, values: Vec<f64>) -> Run {
    Run {
        elements: result.steps[0].field.elements,
        nodes: result.steps[0].field.nodes.len(),
        values,
    }
}
