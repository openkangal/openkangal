// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a graph works on: designs that can be made with other dimensions,
//! and computed.

use crate::task::{Outputs, Refusal, Task};
use kangal_artisan::{CancelToken, Handle, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A value for a dimension.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    /// The dimension, as the option `of` of its block names it.
    pub of: String,
    pub value: f64,
}

/// What a block wants to know of a design: its type and its settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub block: String,
    pub options: BTreeMap<String, Value>,
}

/// The values for each question, or why there are none.
pub type Answers = Vec<(Ask, Result<Vec<Value>, String>)>;

/// The changes of answers, in the order of the dimensions asked for.
pub type Slopes = Vec<(Ask, Result<Vec<f64>, String>)>;

pub trait World {
    /// The value dimension `of` has in the model now.
    fn now(&self, of: &str) -> Result<f64, String>;

    /// What a design would be computed from: another one when anything of the
    /// documents changed that can change an answer. It must not depend on
    /// the values the dimensions `varied` have in the model.
    fn stamp(&self, varied: &[String]) -> u64;

    /// Makes the design with the values of `design`, leaving the model as it
    /// is, and answers `asks`; more answers than asked for are kept too. The
    /// error says why the design cannot be made. An analysis that fails is no
    /// such error but the answer to those who ask for it. What a cancelled
    /// call gives is not used.
    fn compute(
        &mut self,
        design: &[Setting],
        asks: &[Ask],
        cancel: &CancelToken,
    ) -> Result<Answers, String>;

    /// How the answers to `asks`, a number each, change for 1 more of each of
    /// the dimensions `by`, at `design`, for which they were given. An error
    /// says why that is not known; one left out is not known either.
    fn slopes(
        &mut self,
        _design: &[Setting],
        _asks: &[Ask],
        _by: &[String],
        _cancel: &CancelToken,
    ) -> Slopes {
        Slopes::new()
    }

    /// The same designs computed on finer meshes, to see whether the best
    /// one holds there too; none: there is nothing to make finer.
    fn finer(&self) -> Option<Box<dyn World + '_>> {
        None
    }

    /// Why no design can be computed, whatever its values, as the answers of
    /// the last one say it: a run then ends with it. None: another design may
    /// do better.
    fn never(&self) -> Option<String> {
        None
    }

    /// Which of the reasons the last call of [`World::compute`] gave is only
    /// that a limit of time or memory, or a stop, ended it: a search then
    /// learns nothing about the design from it.
    fn unfinished(&self) -> Option<String> {
        None
    }

    /// What the answer to `ask` depends on in the documents for the design of
    /// `settings`: only the documents and settings that can change it. The
    /// values the dimensions of `settings` have in the model do not count.
    fn stamp_of(&self, settings: &[Setting], ask: &Ask) -> u64 {
        let _ = (settings, ask);
        0
    }

    /// Computes a block with inputs for the design of `settings`, leaving
    /// the model as it is. A result too large for a wire is kept here and
    /// handed on as a [`Handle`] with the key of the task.
    fn perform(
        &mut self,
        settings: &[Setting],
        task: &Task,
        cancel: &CancelToken,
    ) -> Result<Outputs, Refusal> {
        let _ = (settings, cancel);
        Err(Refusal::Task(format!(
            "nothing here computes a block {}",
            task.ask.block
        )))
    }

    /// Is the result `handle` stands for still at hand?
    fn keeps(&self, handle: &Handle) -> bool {
        let _ = handle;
        true
    }
}
