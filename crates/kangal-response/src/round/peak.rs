// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest answer over a range of frequencies.

use crate::ResponseError;

/// Golden sections around the best frequency of the even steps.
const ROUNDS: usize = 24;

/// Where `of` is largest in `[low, high]` and how large: looked for in even
/// steps no longer than `step`, then by golden sections around the best.
pub fn largest(
    [low, high]: [f64; 2],
    step: f64,
    mut of: impl FnMut(f64) -> Result<f64, ResponseError>,
) -> Result<(f64, f64), ResponseError> {
    if !(low.is_finite() && high > low && step > 0.0) {
        return Err(ResponseError::BadValue("the range of frequencies"));
    }
    let count = ((high - low) / step).ceil().clamp(2.0, 1e5) as usize;
    let step = (high - low) / count as f64;
    let mut best = (low, f64::NEG_INFINITY);
    for i in 0..=count {
        let at = low + step * i as f64;
        let v = of(at)?;
        if v > best.1 {
            best = (at, v);
        }
    }
    let golden = 0.5 * (5.0_f64.sqrt() - 1.0);
    let [mut a, mut b] = [(best.0 - step).max(low), (best.0 + step).min(high)];
    let [mut x, mut y] = [b - golden * (b - a), a + golden * (b - a)];
    let [mut at_x, mut at_y] = [of(x)?, of(y)?];
    for _ in 0..ROUNDS {
        for found in [(x, at_x), (y, at_y)] {
            if found.1 > best.1 {
                best = found;
            }
        }
        if at_x > at_y {
            (b, y, at_y) = (y, x, at_x);
            x = b - golden * (b - a);
            at_x = of(x)?;
        } else {
            (a, x, at_x) = (x, y, at_y);
            y = a + golden * (b - a);
            at_y = of(y)?;
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_peak_between_the_steps_is_found() {
        let of = |w: f64| Ok(1.0 / ((w - 3.1234567).powi(2) + 1e-4));
        let (at, v) = largest([1.0, 5.0], 0.01, of).unwrap();
        assert!(
            (at - 3.1234567).abs() < 1e-6 && (v - 1e4).abs() < 1e-2,
            "{at} {v}"
        );
        assert!(largest([1.0, 1.0], 0.1, |_| Ok(0.0)).is_err());
    }
}
