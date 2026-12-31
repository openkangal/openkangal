// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unequal spacing and staggered rows of a pattern
//! (docs/design/part-options.md §4).

use serde::{Deserialize, Serialize};

/// Every other row of a rectangular pattern's second direction moved along
/// the first one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stagger {
    /// By half the spacing of the first direction (a triangular grid).
    Half,
    /// By this many mm.
    Step(f64),
}

/// Step `k` (0-based: from instance `k + 1` to the next) of a list where a
/// missing one is `usual`.
pub fn step_at(steps: &[f64], k: usize, usual: f64) -> f64 {
    steps.get(k).copied().unwrap_or(usual)
}

/// Is every step of a row of `n` instances more than nothing?
pub(super) fn positive_steps(steps: &[f64], n: u32, usual: f64) -> bool {
    (0..n.saturating_sub(1) as usize).all(|k| {
        let s = step_at(steps, k, usual);
        s.is_finite() && s > 0.0
    })
}

/// Where instance `i` (0-based) is from the original in `row` (1-based),
/// with unequal steps.
pub(super) fn offset(steps: &[f64], usual: f64, i: u32, row: u32) -> f64 {
    let at = |n: u32| -> f64 { (0..n as usize).map(|k| step_at(steps, k, usual)).sum() };
    at(i) - at(row.saturating_sub(1))
}

/// The steps from the first instance to the last, added up.
pub(super) fn total(steps: &[f64], n: u32, usual: f64) -> f64 {
    (0..n.saturating_sub(1) as usize)
        .map(|k| step_at(steps, k, usual))
        .sum()
}

/// `steps` as a dialog or a parameter edits step `k`: the list filled up to
/// it with the usual spacing.
pub fn set_step(steps: &mut Vec<f64>, k: usize, usual: f64, v: f64) {
    while steps.len() <= k {
        steps.push(usual);
    }
    steps[k] = v;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_count_from_the_original() {
        let steps = [10.0, 30.0];
        let at: Vec<f64> = (0..4).map(|i| offset(&steps, 5.0, i, 2)).collect();
        assert_eq!(at, [-10.0, 0.0, 30.0, 35.0]);
        assert_eq!(total(&steps, 4, 5.0), 45.0);
        assert!(positive_steps(&steps, 4, 5.0));
        assert!(!positive_steps(&[10.0, 0.0], 3, 5.0));
        // A step past the last instance does not count.
        assert!(positive_steps(&[10.0, 0.0], 2, 5.0));
    }

    #[test]
    fn a_step_set_ahead_of_the_list_keeps_the_usual_ones_before_it() {
        let mut steps = vec![7.0];
        set_step(&mut steps, 2, 5.0, 9.0);
        assert_eq!(steps, [7.0, 5.0, 9.0]);
    }
}
