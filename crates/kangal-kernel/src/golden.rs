// SPDX-License-Identifier: AGPL-3.0-or-later
//! Golden section: the largest value of a function between two places.

const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// The place between `a` and `b` where `value` is largest, and that value.
/// `value` rises to one peak there and falls after it; where it has several
/// one of them is found. Negative infinity stands for no value.
pub fn highest(a: f64, b: f64, value: impl Fn(f64) -> f64) -> (f64, f64) {
    let (mut a, mut b) = (a, b);
    let mut one = b - GOLDEN * (b - a);
    let mut two = a + GOLDEN * (b - a);
    let (mut v1, mut v2) = (value(one), value(two));
    let mut best = if v1 > v2 { (one, v1) } else { (two, v2) };
    for _ in 0..40 {
        if v1 > v2 {
            (b, two, v2) = (two, one, v1);
            one = b - GOLDEN * (b - a);
            v1 = value(one);
            if v1 > best.1 {
                best = (one, v1);
            }
        } else {
            (a, one, v1) = (one, two, v2);
            two = a + GOLDEN * (b - a);
            v2 = value(two);
            if v2 > best.1 {
                best = (two, v2);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::highest;

    #[test]
    fn peaks_inside_and_at_an_end_are_found() {
        let (t, v) = highest(0.0, 3.0, |t| 5.0 - (t - 1.2) * (t - 1.2));
        assert!((t - 1.2).abs() < 1e-6 && (v - 5.0).abs() < 1e-12);
        let (t, _) = highest(0.0, 3.0, |t| t);
        assert!((t - 3.0).abs() < 1e-6);
    }
}
