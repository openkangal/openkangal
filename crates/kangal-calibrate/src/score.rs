// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which of several laws through the same points: how far each is off against
//! how many constants it took (Akaike 1974, corrected for few points).

/// The score of a law with `constants` numbers through `points` points whose
/// squared differences add up to `rest`; the least one is best. The scatter
/// counts as one constant more. `None`: too few points for so many constants.
pub fn score(rest: f64, points: usize, constants: usize) -> Option<f64> {
    let (n, k) = (points as f64, constants as f64 + 1.0);
    if n - k - 1.0 <= 0.0 {
        return None;
    }
    // Points without any scatter leave the count of constants to decide.
    let rest = (rest / n).max(1e-24);
    Some(n * rest.ln() + 2.0 * k + 2.0 * k * (k + 1.0) / (n - k - 1.0))
}

/// A score that is not more than this above the least is as good.
const AS_GOOD: f64 = 2.0;

/// The place of the law to take of `[score, constants]`: among those as good as
/// the best the one with the fewest constants.
pub fn chosen(all: &[(f64, usize)]) -> Option<usize> {
    let least = all.iter().map(|a| a.0).fold(f64::INFINITY, f64::min);
    let good = all.iter().enumerate().filter(|a| a.1 .0 <= least + AS_GOOD);
    let best = good.min_by(|a, b| {
        (a.1 .1, a.1 .0)
            .partial_cmp(&(b.1 .1, b.1 .0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    best.map(|b| b.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_cost_and_differences_cost() {
        // By hand: 10 ln 1 + 2 * 3 + 2 * 3 * 4 / 6.
        assert!((score(10.0, 10, 2).unwrap() - 10.0).abs() < 1e-12);
        assert_eq!(score(1.0, 4, 2), None);
        assert_eq!(chosen(&[(5.0, 4), (6.5, 2), (9.0, 1)]), Some(1));
        assert_eq!(chosen(&[(5.0, 2), (4.0, 2)]), Some(1));
        assert_eq!(chosen(&[]), None);
    }
}
