// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a rising function meets a value, both on logarithmic scales: laws of
//! powers are straight there, so few tries do.

use crate::DieError;

const TRIES: usize = 200;
const NEAR: f64 = 1e-10;

/// `x > 0` with `f(x) = to`, for `f` that rises from 0; `first`: a guess.
pub fn meet(
    what: &'static str,
    to: f64,
    first: f64,
    mut f: impl FnMut(f64) -> Result<f64, DieError>,
) -> Result<f64, DieError> {
    if !(first > 0.0 && first.is_finite() && to > 0.0 && to.is_finite()) {
        return Err(DieError::Value(what));
    }
    let mut off = |ln_x: f64| -> Result<f64, DieError> {
        // Below a yield stress nothing flows at all.
        Ok(f(ln_x.exp())?.max(f64::MIN_POSITIVE).ln() - to.ln())
    };
    let start = (first.ln(), off(first.ln())?);
    // Outwards until the value lies between.
    let (mut low, mut high) = (start, start);
    let mut step = 0.5;
    for _ in 0..TRIES {
        if low.1 > 0.0 {
            let x = low.0 - step;
            high = low;
            low = (x, off(x)?);
        } else if high.1 < 0.0 {
            let x = high.0 + step;
            low = high;
            high = (x, off(x)?);
        } else {
            break;
        }
        step *= 1.5;
    }
    if !(low.1 <= 0.0 && high.1 >= 0.0) {
        return Err(DieError::Unsettled(what));
    }
    if low.1 == high.1 {
        return Ok(low.0.exp());
    }
    // A straight line between the two; an end that stays counts half the next time.
    let (mut below, mut above) = (low.1, high.1);
    let mut kept = 0;
    for i in 0..TRIES {
        let part = (below / (below - above)).clamp(0.0, 1.0);
        let x = match i % 8 {
            7 => 0.5 * (low.0 + high.0),
            _ => low.0 + part * (high.0 - low.0),
        };
        let v = off(x)?;
        if v.abs() < NEAR || high.0 - low.0 < 1e-13 {
            return Ok(x.exp());
        }
        if v < 0.0 {
            low = (x, v);
            below = v;
            if kept == -1 {
                above *= 0.5;
            }
            kept = -1;
        } else {
            high = (x, v);
            above = v;
            if kept == 1 {
                below *= 0.5;
            }
            kept = 1;
        }
    }
    Err(DieError::Unsettled(what))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_power_and_a_yielding_body_are_met() {
        for first in [1e-3, 1.0, 1e5] {
            let x = meet("x", 5.0, first, |x| Ok(3.0 * x.powf(2.5))).unwrap();
            assert!((3.0 * x.powf(2.5) - 5.0).abs() < 1e-8, "{x}");
            let x = meet("x", 2.0, first, |x| Ok((x - 1.0_f64).max(0.0))).unwrap();
            assert!((x - 3.0).abs() < 1e-8, "{x}");
        }
        assert!(meet("x", -1.0, 1.0, Ok).is_err());
    }
}
