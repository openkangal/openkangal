// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the cells held at the last steps in time (second order backwards).

use super::point::Five;

#[derive(Default)]
pub(super) struct Past {
    /// How long this step is, and the one before, s.
    steps: [f64; 2],
    /// The newest first.
    held: Vec<Vec<Five>>,
}

impl Past {
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// `held`: at the start of a step of `step` s.
    pub fn remember(&mut self, held: Vec<Five>, step: f64) {
        self.steps = [step, self.steps[0]];
        self.held.insert(0, held);
        self.held.truncate(2);
    }

    /// The step that begins there is `step` long after all.
    pub fn shorter(&mut self, step: f64) {
        self.steps[0] = step;
    }

    /// Weights of the new and the old values, 1/s.
    pub fn weights(&self) -> (f64, [f64; 2]) {
        let [step, before] = self.steps;
        crate::solve::weights(self.held.len(), step, before)
    }

    /// What a cubic metre of a cell loses per second by changing to `now`.
    pub fn slows(&self, cell: usize, now: Five) -> Five {
        let (new, old) = self.weights();
        (self.held.iter().zip(old)).fold(now * -new, |sum, (h, w)| sum + h[cell] * w)
    }
}
