// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a point lies in each variable: a part of the range, 0 to 1, or one
//! of a set of choices (docs/design/goal-search.md, "Choices").
//!
//! A search works with rows of numbers. A choice is such a number too, far
//! above any part of a range, so that the two are never mixed up. Two
//! choices are the same or not: none lies between two others, and none is
//! nearer to one than to another.

/// Numbers from here on are choices. Parts of ranges stay far below.
const CHOICE: f64 = 1e9;

/// Choice `n` as a place.
pub(crate) fn choice(n: usize) -> f64 {
    CHOICE + n as f64
}

/// Which choice `place` is; none: it is a part of a range.
pub(crate) fn chosen(place: f64) -> Option<usize> {
    (place >= CHOICE).then(|| (place - CHOICE) as usize)
}

/// From `b` to `a`: a whole range between two choices.
pub(crate) fn gap(a: f64, b: f64) -> f64 {
    match (chosen(a), chosen(b)) {
        (None, None) => a - b,
        (a, b) if a == b => 0.0,
        _ => 1.0,
    }
}

/// `place` held between `low` and `high`, unless it is a choice.
pub(crate) fn held(place: f64, low: f64, high: f64) -> f64 {
    match chosen(place) {
        Some(_) => place,
        None => place.clamp(low, high),
    }
}

/// Do two points have the same choices?
pub(crate) fn same_choices(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(a, b)| chosen(*a) == chosen(*b))
}

pub(crate) fn distance2(a: &[f64], b: &[f64]) -> f64 {
    let gaps = a.iter().zip(b).map(|(a, b)| gap(*a, *b));
    gaps.map(|d| d * d).sum()
}

pub(crate) fn distance_max(a: &[f64], b: &[f64]) -> f64 {
    let gaps = a.iter().zip(b).map(|(a, b)| gap(*a, *b).abs());
    gaps.fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_the_same_or_a_whole_range_apart() {
        let [a, b, c] = [0, 1, 700].map(choice);
        assert_eq!(chosen(c), Some(700));
        assert_eq!(chosen(0.7), None);
        assert_eq!(gap(a, a), 0.0);
        assert_eq!(gap(a, b), gap(a, c));
        assert_eq!(held(b, 0.0, 1.0), b);
        assert_eq!(distance2(&[0.2, a], &[0.2, c]), 1.0);
        assert!(!same_choices(&[0.2, a], &[0.2, c]) && same_choices(&[0.1, a], &[0.9, a]));
    }
}
