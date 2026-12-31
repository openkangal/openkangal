// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts drawn by chance and the share of them that fail (Metropolis and Ulam
//! 1949), on runs that are computed or on a fit through runs.

use super::share::bounds;
use super::{all_usable, Law, NoShare};
use crate::random::Random;
use crate::study::Limit;
use crate::trust::{Level, Trust};

/// What the share was counted on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Basis {
    /// Every part was computed.
    Runs,
    /// Read from curves through runs: of the worst of them how much of the
    /// change it foretells ([`Trust::explained`]).
    Fit { explained: f64 },
}

/// The share of parts that fail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub share: f64,
    /// The true share lies between these in 95 of 100 cases. On a fit its
    /// own error is in them.
    pub bounds: [f64; 2],
    pub parts: usize,
    pub failed: usize,
    pub basis: Basis,
}

/// So much of the parts may lie outside what the runs of a fit cover.
const OUTSIDE: f64 = 0.01;
/// The error of a fit is counted so often to each side.
const DOUBTED: f64 = 2.0;

/// The inputs of `count` parts: a value of each of `laws`. They do not depend
/// on each other. The first ones stay the same when more are asked for.
pub fn drawn(laws: &[Law], count: usize, seed: u64) -> Result<Vec<Vec<f64>>, NoShare> {
    all_usable(laws)?;
    let mut random = Random::new(seed);
    Ok((0..count)
        .map(|_| laws.iter().map(|l| l.at(random.normal())).collect())
        .collect())
}

/// The share when `failed` of `parts` that were computed fail. A part that
/// could not be computed belongs to neither.
pub fn counted(failed: usize, parts: usize) -> Result<Share, NoShare> {
    if parts == 0 || failed > parts {
        return Err(NoShare::NoParts);
    }
    Ok(Share {
        share: failed as f64 / parts as f64,
        bounds: bounds(failed, parts),
        parts,
        failed,
        basis: Basis::Runs,
    })
}

/// The share of `count` parts read from fits: a part fails when one of its
/// values breaks its limit. Refused when a fit does not foretell its own runs,
/// or the inputs scatter beyond them.
pub fn on_fits(
    laws: &[Law],
    fits: &[(&Trust, &Limit)],
    count: usize,
    seed: u64,
) -> Result<Share, NoShare> {
    if fits.is_empty() || count == 0 {
        return Err(NoShare::NoParts);
    }
    if let Some(n) = fits.iter().position(|(f, _)| f.level() == Level::No) {
        return Err(NoShare::BadFit(n));
    }
    let parts = drawn(laws, count, seed)?;
    let is_outside = |p: &&Vec<f64>| fits.iter().any(|(f, _)| !f.is_within(p));
    let outside = parts.iter().filter(is_outside).count() as f64 / count as f64;
    if outside > OUTSIDE {
        return Err(NoShare::Outside(outside));
    }
    // As the fits have it, and when all of them are off to the good or to the
    // bad side.
    let mut failed = [0usize; 3];
    for p in &parts {
        let values: Vec<f64> = fits.iter().map(|(f, _)| f.value(p)).collect();
        for (failed, side) in failed.iter_mut().zip([0.0, -1.0, 1.0]) {
            let breaks = |((fit, limit), v): (&(&Trust, &Limit), &f64)| {
                let worse = crate::point::signed(limit.sense, 1.0);
                !limit.holds(v + side * worse * DOUBTED * fit.error())
            };
            *failed += usize::from(fits.iter().zip(&values).any(breaks));
        }
    }
    let explained = fits.iter().map(|(f, _)| f.explained());
    Ok(Share {
        share: failed[0] as f64 / count as f64,
        bounds: [bounds(failed[1], count)[0], bounds(failed[2], count)[1]],
        parts: count,
        failed: failed[0],
        basis: Basis::Fit {
            explained: explained.fold(1.0, f64::min),
        },
    })
}
