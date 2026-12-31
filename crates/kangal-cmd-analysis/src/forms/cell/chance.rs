// SPDX-License-Identifier: AGPL-3.0-or-later
//! Balls or rods laid by chance in a filler: three boxes with other places and
//! one with twice as many pieces, whose mean is the result and whose
//! differences are its doubt.

use super::{refuse, why, Given};
use crate::analysis::Settings;
use kangal_analysis::AnalysisError;
use kangal_generate::{CellError, EvenCell};
use kangal_mixture::Strewn;

/// Boxes with other places, and the one with more pieces.
const BOXES: usize = 4;

pub(super) fn strewn(
    s: &Settings,
    given: &Given,
    told: &dyn Fn(f64),
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<(EvenCell, f64), AnalysisError> {
    if given.stuffs.filler.is_none() {
        return Err(refuse(
            "pieces that touch nothing need something round them: type the stiffness of what \
             fills the gaps",
        ));
    }
    let is_rods = s.chosen("cell") == "rods";
    let slender = if is_rods { s.get("slender") } else { 1.0 };
    let (x, y) = (0.01 * s.get("lie_x"), 0.01 * s.get("lie_y"));
    if is_rods && x + y > 1.0 + 1e-9 {
        return Err(refuse(
            "more than all of the rods lie along X and Y: the two parts make 100 % at most",
        ));
    }
    let lie = match is_rods {
        true => [x, y, (1.0 - x - y).max(0.0)],
        false => [1.0 / 3.0; 3],
    };
    let (pieces, seed) = (s.count("pieces"), s.count("seed") as u64);
    let mut all = Vec::with_capacity(BOXES);
    for n in 0..BOXES {
        told(n as f64 / BOXES as f64);
        let count = if n + 1 == BOXES { 2 * pieces } else { pieces };
        let share = 0.01 * s.get("share");
        let seed = seed.wrapping_mul(BOXES as u64) + n as u64;
        let own = Strewn::new(count, share, slender, lie, seed, &|| stopped())
            .map_err(|e| why(CellError::Strewn(e)))?;
        all.push(EvenCell::strewn(&own, given.voxels, &given.stuffs, stopped).map_err(why)?);
    }
    EvenCell::mean_of(&all).ok_or_else(|| why(CellError::Loose))
}
