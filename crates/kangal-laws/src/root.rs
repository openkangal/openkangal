// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a falling function is zero between two ends, without its slope.

const ROUNDS: usize = 200;

/// The place between `low` and `high` where `f` is zero; `f(low)` is not
/// negative and `f(high)` not positive. A line through both ends, with the
/// weight of an end that stays halved (the Illinois form), and a cut in the
/// middle whenever the ends do not close in by half in three rounds. A value
/// that is no number counts as below zero.
pub fn falling(low: f64, high: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mut a, mut b) = (low, high);
    let known = |v: f64| if v.is_nan() { f64::NEG_INFINITY } else { v };
    let (mut fa, mut fb) = (known(f(a)), known(f(b)));
    if fa <= 0.0 {
        return a;
    }
    if fb >= 0.0 {
        return b;
    }
    let mut side = 0;
    let mut width = b - a;
    for round in 0..ROUNDS {
        if b - a <= 4.0 * f64::EPSILON * a.abs().max(b.abs()) {
            break;
        }
        let line = b - fb * (b - a) / (fb - fa);
        let slow = round % 3 == 2 && {
            let slow = b - a > 0.5 * width;
            width = b - a;
            slow
        };
        let x = match line > a && line < b && !slow {
            true => line,
            false => 0.5 * (a + b),
        };
        let v = known(f(x));
        if v == 0.0 {
            return x;
        }
        if v > 0.0 {
            (a, fa) = (x, v);
            if side == 1 {
                fb *= 0.5;
            }
            side = 1;
        } else {
            (b, fb) = (x, v);
            if side == 2 {
                fa *= 0.5;
            }
            side = 2;
        }
    }
    0.5 * (a + b)
}

#[cfg(test)]
mod tests {
    use super::falling;

    #[test]
    fn a_steep_and_a_flat_function_end_at_their_zero() {
        assert!((falling(0.0, 10.0, |x| 2.0 - x * x) - 2f64.sqrt()).abs() < 1e-14);
        assert!((falling(0.0, 1.0, |x| 1e-3 - x.powi(9)) - 1e-3f64.powf(1.0 / 9.0)).abs() < 1e-13);
        // Beyond 0.5 there is no answer.
        let part = |x: f64| if x > 0.5 { f64::NAN } else { 0.3 - x };
        assert!((falling(0.0, 1.0, part) - 0.3).abs() < 1e-14);
        assert_eq!(falling(0.0, 1.0, |_| -1.0), 0.0);
        assert_eq!(falling(0.0, 1.0, |_| 1.0), 1.0);
    }
}
