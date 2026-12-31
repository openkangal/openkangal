// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pressures as levels, and which frequencies are worth a picture.

use super::PASCAL;
use kangal_sound::levels::{a_weighting, of_pressure, IN_AIR, IN_LIQUID};

/// A pressure below this, Pa, has no level: pictures would run to minus
/// infinity where the sound cancels.
const SILENCE: f64 = 1e-9;

/// How levels are counted.
#[derive(Clone, Copy)]
pub(super) struct Levels {
    pub(super) in_air: bool,
    /// As the ear hears them?
    pub(super) weighted: bool,
}

impl Levels {
    /// The level of a pressure of this size (MPa) at a frequency.
    pub(super) fn of(self, size: f64, frequency: f64) -> f64 {
        let reference = if self.in_air { IN_AIR } else { IN_LIQUID };
        let ear = if self.weighted {
            a_weighting(frequency)
        } else {
            0.0
        };
        of_pressure((size / PASCAL).max(SILENCE), reference) + ear
    }
}

/// The `count` most telling places of a curve, rising: its peaks, the highest
/// first, and evenly spread places when it has fewer.
pub(super) fn telling(curve: &[f64], count: usize) -> Vec<usize> {
    let last = curve.len() - 1;
    let is_peak = |i: &usize| {
        let i = *i;
        (i == 0 || curve[i] > curve[i - 1]) && (i == last || curve[i] >= curve[i + 1])
    };
    let mut out: Vec<usize> = (0..curve.len()).filter(is_peak).collect();
    out.sort_by(|a, b| curve[*b].total_cmp(&curve[*a]));
    out.truncate(count);
    let spread = (0..count).map(|k| k * last / count.saturating_sub(1).max(1));
    for i in spread {
        if out.len() < count && !out.contains(&i) {
            out.push(i);
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_taken_at_the_peaks_first() {
        let curve = [0.0, 3.0, 1.0, 5.0, 2.0, 2.5, 0.0];
        assert_eq!(telling(&curve, 2), [1, 3]);
        assert_eq!(telling(&curve, 3), [1, 3, 5]);
        // Two more, evenly spread.
        assert_eq!(telling(&curve, 5), [0, 1, 3, 4, 5]);
        assert_eq!(telling(&[1.0], 6), [0]);
    }
}
