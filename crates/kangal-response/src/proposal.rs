// SPDX-License-Identifier: AGPL-3.0-or-later
//! Between which frequencies to shake a part whose natural motions are known
//! (docs/design/response-cases.md, "Range from the natural frequencies").

use crate::coverage::REACH;

/// A range that ends exactly where the motions reach far enough would lack by
/// the last digit what [`crate::Verdict`] asks for.
const INSIDE: f64 = 1.0 - 1e-6;
/// Of the first motion: where a range begins that cannot begin at rest.
const BEGINS: f64 = 0.1;

/// From and to, Hz: up to where the motions `found` (Hz, in any order) still
/// stand for the part. `at_rest`: may it begin at 0 Hz? `None`: too few are
/// found, as not even the first one would lie inside.
pub fn proposed_range(found: &[f64], at_rest: bool) -> Option<[f64; 2]> {
    let all = || found.iter().copied().filter(|f| *f > 0.0 && f.is_finite());
    let first = all().reduce(f64::min)?;
    let to = all().reduce(f64::max)? / REACH * INSIDE;
    let from = if at_rest { 0.0 } else { BEGINS * first };
    (first < to).then_some([from, to])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slender bar held at one end bends at 1 : 6.267 : 17.547.
    #[test]
    fn three_bending_motions_of_a_bar_reach_past_the_second() {
        let [from, to] = proposed_range(&[100.0, 626.7, 1754.7], true).unwrap();
        assert_eq!(from, 0.0);
        assert!((to - 1169.8).abs() < 0.01, "{to}");
        assert!(1754.7 / to >= REACH);
        assert_eq!(proposed_range(&[100.0, 626.7], false).unwrap()[0], 10.0);
    }

    #[test]
    fn too_few_motions_propose_nothing() {
        for few in [&[][..], &[100.0], &[100.0, 149.0]] {
            assert_eq!(proposed_range(few, true), None, "{few:?}");
        }
    }
}
