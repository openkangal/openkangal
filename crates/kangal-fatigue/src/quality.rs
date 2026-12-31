// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a fatigue result can be trusted. Life goes with a high power of
//! the stress, so a small error of the static case is a large one here.

use crate::case::FatigueCase;
use crate::diagram::sensitivity;
use crate::error::FatigueError;
use crate::result::{FatigueResult, State};

/// Whether the worst node reaches the wanted life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Also with stresses that are too low by the error.
    Holds,
    /// Not even with stresses that are too high by the error.
    Fails,
    /// The error of the stresses decides: refine the mesh there.
    Uncertain,
}

/// The worst node with stresses off by a given part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// The life with larger stresses.
    pub shortest: f64,
    /// The life with smaller stresses.
    pub longest: f64,
    pub verdict: Verdict,
    /// Nodes with a life outside what the S-N curve tells.
    pub outside: usize,
}

/// Judges `result` of `case` when its stresses may be off by the part
/// `error`, for example the estimated error of the static case at the worst
/// node. A constant stress is taken as exact.
pub fn judge_quality(
    case: &FatigueCase,
    result: &FatigueResult,
    error: f64,
) -> Result<Quality, FatigueError> {
    if !(0.0..1.0).contains(&error) {
        return Err(FatigueError::BadInput(
            "an error of the stresses from 0 to below 1",
        ));
    }
    let ends = sensitivity(case, result.worst.node, &[1.0 + error, 1.0 - error])?;
    let (shortest, longest) = (ends[0].life, ends[1].life);
    let outside = |s: &&State| matches!(s, State::AboveCurve | State::Broken);
    Ok(Quality {
        shortest,
        longest,
        verdict: if shortest >= case.wanted {
            Verdict::Holds
        } else if longest < case.wanted {
            Verdict::Fails
        } else {
            Verdict::Uncertain
        },
        outside: result.state.iter().filter(outside).count(),
    })
}
