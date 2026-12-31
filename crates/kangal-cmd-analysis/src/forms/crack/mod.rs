// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of cracks (docs/design/cracks.md). What they have in common
//! is here: what the material stands and where the crack is; each kind has a
//! folder of its own.

mod case;
mod growth;
mod limit;
mod place;
mod pressure;
mod words;

pub(super) use case::WINDOW as CASE;
pub(super) use growth::WINDOW as GROWTH;

use kangal_analysis::AnalysisError;

/// `MPa·√mm` in `MPa·√m`, the unit K is held in outside the engine.
const ROOT_OF_METRE: f64 = 31.622_776_601_683_793;

fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}
