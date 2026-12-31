// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size of a part as a number (docs/design/standard-parts.md section 4),
//! so that a formula can choose it: "M8" is 8, the bearing 6204 is the shaft
//! it goes on, 20, a beam its height.

use crate::catalogue;
use crate::family::{Choice, Family};

/// The number of a size, mm.
pub fn of(family: &dyn Family, size: &str) -> Option<f64> {
    if let Some(number) = family.number(size) {
        return Some(number);
    }
    if size.starts_with('M') {
        return first_number(size);
    }
    let seat = || {
        let data = catalogue::data(&Choice::new(family.about().id, size)).ok()?;
        Some(data.seat.diameter).filter(|d| *d > 0.0)
    };
    seat().or_else(|| first_number(size))
}

/// The size for a number: the smallest that is not below it, else the
/// largest there is. Of several (M8 and M8x1; 6004, 6204 and 6304) the one
/// written most like `now`.
pub fn at_least(family: &dyn Family, now: &str, number: f64) -> Option<&'static str> {
    let sizes = family.sizes().into_iter();
    let known: Vec<(f64, &'static str)> = sizes.filter_map(|s| Some((of(family, s)?, s))).collect();
    let enough = known.iter().map(|k| k.0).filter(|n| *n >= number - 1e-9);
    let most = known.iter().map(|k| k.0).fold(f64::NEG_INFINITY, f64::max);
    let wanted = enough.fold(f64::INFINITY, f64::min).min(most);
    let fitting = known.iter().filter(|k| k.0 == wanted).map(|k| k.1);
    most_like(fitting, now)
}

/// Of `sizes` the one written most like `now`, then the shortest.
pub(crate) fn most_like(
    sizes: impl Iterator<Item = &'static str>,
    now: &str,
) -> Option<&'static str> {
    sizes.max_by_key(|s| (*s == now, alike(s, now), std::cmp::Reverse(s.len())))
}

/// How many letters both begin with.
fn alike(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// The first number in a text: 8 in "M8x1", 60 in "60x40x3".
fn first_number(text: &str) -> Option<f64> {
    let digit = |c: char| c.is_ascii_digit();
    let rest = &text[text.find(digit)?..];
    let end = rest.find(|c| !digit(c) && c != '.').unwrap_or(rest.len());
    rest[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(family: &str, now: &str, number: f64) -> &'static str {
        at_least(catalogue::family(family).unwrap(), now, number).unwrap()
    }

    #[test]
    fn every_size_has_a_number_that_leads_back_to_it() {
        for family in catalogue::all() {
            for size in family.sizes() {
                let id = family.about().id;
                let number = of(*family, size).unwrap_or_else(|| panic!("{id} {size}"));
                assert!(number > 0.0, "{id} {size}");
                assert_eq!(at_least(*family, size, number), Some(size), "{id}");
            }
        }
    }

    #[test]
    fn a_number_between_two_sizes_takes_the_larger() {
        assert_eq!(next("hexagon_screw", "M8", 8.5), "M10");
        assert_eq!(next("hexagon_screw", "M8", 1e6), {
            let family = catalogue::family("hexagon_screw").unwrap();
            let largest = |s: &&str| of(family, s).unwrap();
            let sizes = family.sizes();
            *sizes
                .iter()
                .max_by(|a, b| largest(a).total_cmp(&largest(b)))
                .unwrap()
        });
    }

    /// Another shaft keeps the series of the bearing.
    #[test]
    fn a_bearing_stays_in_its_series() {
        assert_eq!(next("deep_groove_bearing", "6204", 25.0), "6205");
        assert_eq!(next("deep_groove_bearing", "6304", 24.0), "6305");
    }
}
