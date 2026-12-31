// SPDX-License-Identifier: AGPL-3.0-or-later
//! At which frequencies a response is worked out: an even grid with more
//! points around each resonance, where the curve changes within the width of
//! the damping.

use crate::{Modes, ResponseError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    #[default]
    Even,
    /// The same ratio from one to the next.
    Log,
}

/// The frequencies looked at, Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrequencyRange {
    pub from: f64,
    pub to: f64,
    /// How many even pieces.
    pub pieces: usize,
    pub spacing: Spacing,
    /// Adds points at each resonance and around it.
    pub refine: bool,
}

/// Where points stand beside a resonance, in half widths of its peak: at 1
/// it has fallen to 71 %.
const BESIDE: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0, 8.0];
/// The pieces of an integral grow by this away from a resonance.
const GROWTH: f64 = 1.5;

impl FrequencyRange {
    pub fn new(from: f64, to: f64, pieces: usize) -> FrequencyRange {
        FrequencyRange {
            from,
            to,
            pieces,
            spacing: Spacing::Even,
            refine: true,
        }
    }

    /// The frequencies, rising.
    pub fn frequencies(&self, modes: &Modes) -> Result<Vec<f64>, ResponseError> {
        let log = self.spacing == Spacing::Log;
        let begins = if log {
            self.from > 0.0
        } else {
            self.from >= 0.0
        };
        if !(begins && self.to > self.from && self.to.is_finite() && self.pieces > 0) {
            return Err(ResponseError::BadValue("the range of frequencies"));
        }
        let at = |i: usize| {
            let part = i as f64 / self.pieces as f64;
            if log {
                self.from * (self.to / self.from).powf(part)
            } else {
                self.from + part * (self.to - self.from)
            }
        };
        let mut out: Vec<f64> = (0..=self.pieces).map(at).collect();
        // The ends themselves, not rounded ones.
        (out[0], out[self.pieces]) = (self.from, self.to);
        if self.refine {
            for k in 0..modes.len() {
                let own = modes.frequency(k);
                let half = modes.ratio(k) * own;
                if half > 0.0 {
                    out.push(own);
                    out.extend(BESIDE.iter().flat_map(|b| [own - b * half, own + b * half]));
                }
            }
        }
        Ok(tidy(out, [self.from, self.to]))
    }
}

/// The borders of pieces between `range` on each of which the square of the
/// response is smooth: beside every resonance they grow with the distance
/// from it. `breaks` are borders of their own.
pub(crate) fn smooth_pieces(modes: &Modes, range: [f64; 2], breaks: &[f64]) -> Vec<f64> {
    let mut out = breaks.to_vec();
    out.extend(range);
    for k in 0..modes.len() {
        let own = modes.frequency(k);
        // A free motion has no peak.
        if own == 0.0 {
            continue;
        }
        let half = (modes.ratio(k) * own).max(1e-9 * own);
        out.push(own);
        let mut away = 0.5 * half;
        while away < own.max(range[1]) {
            out.extend([own - away, own + away]);
            away *= GROWTH;
        }
    }
    tidy(out, range)
}

/// Sorted, inside `range` and without twins.
fn tidy(mut all: Vec<f64>, [from, to]: [f64; 2]) -> Vec<f64> {
    all.retain(|f| (from..=to).contains(f));
    all.sort_by(f64::total_cmp);
    all.dedup_by(|b, a| *b - *a <= 1e-12 * *b);
    all
}
