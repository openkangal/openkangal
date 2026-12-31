// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running a [`Plan`] (docs/design/study-frame.md, "Compute"). [`Run`]
//! gives one step at a time and is told how it went, so the work itself
//! can be done on a thread or in another process; [`run`] is the plain
//! loop. The document is changed at the end, by [`Report::store`].

use crate::items::{Analysis, Done, ItemId, Settings};
use crate::plan::{Plan, Refused, Step, StepKind};
use crate::state::{Failure, Failures};
use std::collections::{BTreeSet, VecDeque};

/// How a step went.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Computed, with the numbers to keep in the document.
    Done(Settings),
    Failed(String),
    /// Stopped by the user: nothing more is run.
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub item: ItemId,
    pub kind: StepKind,
    pub done: Done,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FailedStep {
    pub item: ItemId,
    pub failure: Failure,
}

/// A step not run because its input `because` failed or was skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub item: ItemId,
    pub because: ItemId,
}

/// What came of a Compute.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub finished: Vec<Finished>,
    pub failed: Vec<FailedStep>,
    pub skipped: Vec<Skipped>,
    pub refused: Vec<Refused>,
    /// The user stopped it; these were not finished.
    pub cancelled: bool,
    pub left: Vec<ItemId>,
}

impl Report {
    /// Writes what was computed into `doc`, and the failures beside it.
    /// Returns whether the document changed. It may have been edited
    /// meanwhile: a result carries the stamp of its input, so one that no
    /// longer fits shows as out of date.
    pub fn store(&self, doc: &mut Analysis, failures: &mut Failures) -> bool {
        let mut changed = false;
        for f in &self.finished {
            let place = match f.kind {
                StepKind::Mesh => doc.mesh_mut(f.item).map(|m| &mut m.done),
                StepKind::Solve => doc.study_mut(f.item).map(|s| &mut s.solution.done),
            };
            if let Some(place) = place {
                *place = Some(f.done.clone());
                changed = true;
            }
            failures.remove(&f.item);
        }
        for f in &self.failed {
            failures.insert(f.item, f.failure.clone());
        }
        changed
    }
}

/// A plan being run.
#[derive(Clone, Debug)]
pub struct Run {
    steps: VecDeque<Step>,
    /// Failed or skipped: nothing that reads them is run.
    broken: BTreeSet<ItemId>,
    report: Report,
}

impl Run {
    pub fn new(plan: Plan) -> Run {
        Run {
            steps: plan.steps.into(),
            broken: BTreeSet::new(),
            report: Report {
                refused: plan.refused,
                ..Report::default()
            },
        }
    }

    /// The step to run now; `None` when there is no more. It stays the same
    /// until [`Run::finish`] says how it went.
    pub fn step(&mut self) -> Option<&Step> {
        while let Some(step) = self.steps.front() {
            let broken = step.inputs.iter().find(|i| self.broken.contains(&i.item));
            let Some(because) = broken.map(|i| i.item) else {
                break;
            };
            let item = step.item;
            self.broken.insert(item);
            self.report.skipped.push(Skipped { item, because });
            self.steps.pop_front();
        }
        self.steps.front()
    }

    /// How many steps are left, the one running included.
    pub fn remaining(&self) -> usize {
        self.steps.len()
    }

    /// The step [`Run::step`] gave went like this.
    pub fn finish(&mut self, outcome: Outcome) {
        if outcome == Outcome::Cancelled {
            self.report.cancelled = true;
            self.report.left = self.steps.drain(..).map(|s| s.item).collect();
            return;
        }
        let Some(Step {
            item, kind, stamp, ..
        }) = self.steps.pop_front()
        else {
            return;
        };
        match outcome {
            Outcome::Done(summary) => self.report.finished.push(Finished {
                item,
                kind,
                done: Done { stamp, summary },
            }),
            Outcome::Failed(reason) => {
                self.broken.insert(item);
                self.report.failed.push(FailedStep {
                    item,
                    failure: Failure { stamp, reason },
                });
            }
            Outcome::Cancelled => {}
        }
    }

    pub fn into_report(self) -> Report {
        self.report
    }
}

/// Runs `plan` with `work` for each step.
pub fn run(plan: Plan, work: &mut dyn FnMut(&Step) -> Outcome) -> Report {
    let mut run = Run::new(plan);
    while let Some(step) = run.step() {
        let outcome = work(step);
        run.finish(outcome);
    }
    run.into_report()
}
