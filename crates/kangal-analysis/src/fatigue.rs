// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fatigue and creep of static results: the door to `kangal-fatigue`
//! (docs/design/fatigue.md).

pub use kangal_fatigue::*;

use crate::StaticResult;

/// The stress fields of static cases for a [`FatigueCase`] or a
/// [`creep::Mission`]. The cases must have been computed on one mesh.
pub fn stress_fields<'a>(
    results: &[&'a StaticResult],
) -> Result<Vec<&'a [[f64; 6]]>, FatigueError> {
    if let Some((first, others)) = results.split_first() {
        for r in others {
            if r.nodes != first.nodes {
                return Err(FatigueError::Together(
                    "the static cases must be computed on the same mesh",
                ));
            }
        }
    }
    Ok(results.iter().map(|r| r.stress.as_slice()).collect())
}
