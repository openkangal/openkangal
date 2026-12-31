// SPDX-License-Identifier: AGPL-3.0-or-later
//! How little a solution can leave of the right side at all.

use crate::SolveError;
use faer::c64;

/// Rounding of a row of `A x`, over the size of its terms.
const ROUNDED: f64 = 8.0 * f64::EPSILON;
/// What may be left of the right side by rounding, at most.
const AT_MOST: f64 = 1e-6;
/// One more round may change the solution by this part of it: five digits hold. A
/// chain of 20 000 links changes by 1e-12, a small room pressed at 20 Hz by 4e-7, a grid
/// 1e-11 beside its resonance by 2e-5.
const HOLDS: f64 = 3e-6;

/// Is `remainder`, what is left of `b` as a part of it, no more than the rounding of
/// `A x` itself? A slender part is moved far by small forces, and a small closed room
/// is pressed much by a slow push: the terms of `A x` are then very much larger than
/// `b`, which they give as their difference, and no solution leaves less although this
/// one is right to many digits. At a resonance without losses anything would pass by
/// this alone, so there is a limit to it, and the solution has to hold: beside a
/// resonance what is left is small too, but it lies in the motion that answers most.
///
/// `whole` is the largest sum of a row of `A`, `b` a length; `more` solves for what is
/// left, the next step of refining.
pub(crate) fn is_all_there_is(
    [remainder, b]: [f64; 2],
    whole: f64,
    x: &[c64],
    more: impl FnOnce() -> Result<Vec<c64>, SolveError>,
) -> Result<bool, SolveError> {
    let size = length(x);
    if !(remainder <= AT_MOST && remainder * b <= ROUNDED * whole * size) {
        return Ok(false);
    }
    Ok(length(&more()?) <= HOLDS * size)
}

pub(crate) fn length(v: &[c64]) -> f64 {
    v.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}
