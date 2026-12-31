// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slope of a law from differences of its stress: twelve answers more for
//! every point. Good for trying a law out and for checking a slope that was
//! worked out; at a corner between two branches of a law it is neither of the
//! two slopes. Design: `docs/design/nonlinear.md`, "A law of its own".

use super::{PointFault, PointLaw, PointStep, MOST_NUMBERS};

/// The change of the strain: rounding grows below it, the bend of the law
/// above it.
const STEP: f64 = 1e-7;

/// The change of the stress with the strain at the end of `step`, for a point
/// that kept `kept` at its start.
pub fn slope_by_differences(
    law: &dyn PointLaw,
    step: &PointStep,
    kept: &[f64],
) -> Result<[[f64; 6]; 6], PointFault> {
    let mut out = [[0.0; 6]; 6];
    if kept.len() > MOST_NUMBERS {
        return Err(PointFault::Failed("it keeps too many numbers"));
    }
    let stress = |j: usize, by: f64| {
        let mut own = PointStep {
            slope: false,
            ..*step
        };
        own.strain[j] += by;
        let mut room = [0.0; MOST_NUMBERS];
        let keeps = &mut room[..kept.len()];
        keeps.copy_from_slice(kept);
        law.answer(&own, kept, keeps).map(|a| a.stress)
    };
    for j in 0..6 {
        let (ahead, behind) = (stress(j, STEP)?, stress(j, -STEP)?);
        for (row, (a, b)) in out.iter_mut().zip(ahead.iter().zip(&behind)) {
            row[j] = (a - b) / (2.0 * STEP);
        }
    }
    Ok(out)
}
