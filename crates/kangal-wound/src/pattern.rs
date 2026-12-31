// SPDX-License-Identifier: AGPL-3.0-or-later
//! In which order the bands fill the body.

use crate::turn::nearest;
use std::f64::consts::TAU;

/// Bands side by side round the cylinder, at the angle `angle`; not a whole number.
pub fn bands_needed(radius: f64, width: f64, angle: f64) -> f64 {
    TAU * radius * angle.cos() / width
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    pub bands: u32,
    /// After so many circuits a band lies beside an earlier one.
    pub beside_after: u32,
    /// By so many bands each circuit goes on, beside whole turns.
    pub steps: u32,
    /// To add to the turn of each circuit, at the ends.
    pub more: f64,
    /// The part of a band that lies on the next one.
    pub overlap: f64,
}

/// A pattern may have so many bands more than needed.
const MORE: u32 = 3;
/// And a band beside an earlier one after at most so many circuits.
const LATEST: u32 = 7;

/// The patterns with the least change of the turn, `turn` that of one circuit there
/// and back.
pub fn patterns(needed: f64, turn: f64, count: usize) -> Vec<Pattern> {
    let mut out = Vec::new();
    if !(needed >= 1.0 && needed < 1e5 && turn.is_finite()) {
        return out;
    }
    let least = needed.ceil() as u32;
    for bands in least.max(2)..least.max(2) + MORE {
        for beside_after in 1..=LATEST {
            // k p = 1 or -1 by the count of the bands leaves no common divisor, so
            // every place is filled once.
            for steps in 1..bands {
                let left = u64::from(steps) * u64::from(beside_after) % u64::from(bands);
                if left != 1 && left != u64::from(bands) - 1 {
                    continue;
                }
                out.push(Pattern {
                    bands,
                    beside_after,
                    steps,
                    more: nearest(TAU * f64::from(steps) / f64::from(bands) - turn),
                    overlap: f64::from(bands) / needed - 1.0,
                });
            }
        }
    }
    out.sort_by(|a, b| a.more.abs().total_cmp(&b.more.abs()));
    out.truncate(count);
    out
}
