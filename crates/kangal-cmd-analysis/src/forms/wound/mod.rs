// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of numbers alone about wound and cured laminates
//! (docs/design/winding-and-curing.md). What they ask for and give is
//! `kangal_model::analysis::{WINDING, CURING, CURED_CORNER}`; `kangal-wound` computes.

mod corner;
mod curing;
mod winding;
mod windows;

pub(super) use windows::{CORNER_WINDOW, CURING_WINDOW, WINDING_WINDOW};

use crate::analysis::{FormValues, Values};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Outcome, Parts};
use kangal_analysis::AnalysisError;
use kangal_wound::WoundError;

const PERCENT: f64 = 1e-2;

fn failed(e: WoundError) -> AnalysisError {
    AnalysisError::Condition(e.to_string())
}

fn numbers(values: FormValues) -> Outcome {
    Ok(Computed {
        values: Values::Form(values),
        fields: Fields::default(),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts::default(),
    })
}
