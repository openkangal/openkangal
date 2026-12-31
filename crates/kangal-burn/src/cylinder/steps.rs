// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steps over the angle, and the search for a pressure.

use crate::BurnError;

/// Rounds that look for a pressure.
const ROUNDS: usize = 200;

/// The angles from `from` to `to`, none further from the next than `step`, with all of `bends`
/// between them.
pub(super) fn angles(from: f64, to: f64, step: f64, bends: &[f64]) -> Vec<f64> {
    let mut marks: Vec<f64> = bends.to_vec();
    marks.retain(|b| *b > from && *b < to);
    marks.push(to);
    marks.sort_by(f64::total_cmp);
    let (mut out, mut last) = (vec![from], from);
    for mark in marks {
        let parts = ((mark - last) / step - 1e-9).ceil().max(0.0) as usize;
        for i in 1..=parts {
            out.push(match i == parts {
                true => mark,
                false => last + (mark - last) * i as f64 / parts as f64,
            });
        }
        last = mark;
    }
    out
}

/// One step of the usual way of the fourth order.
pub(super) fn stepped<const N: usize>(
    at: f64,
    step: f64,
    now: &[f64; N],
    change: impl Fn(f64, &[f64; N]) -> Result<[f64; N], BurnError>,
) -> Result<[f64; N], BurnError> {
    let along = |by: f64, k: &[f64; N]| -> [f64; N] { std::array::from_fn(|i| now[i] + by * k[i]) };
    let k1 = change(at, now)?;
    let k2 = change(at + 0.5 * step, &along(0.5 * step, &k1))?;
    let k3 = change(at + 0.5 * step, &along(0.5 * step, &k2))?;
    let k4 = change(at + step, &along(step, &k3))?;
    Ok(std::array::from_fn(|i| {
        now[i] + step / 6.0 * (k1[i] + 2.0 * (k2[i] + k3[i]) + k4[i])
    }))
}

/// The pressure near `guess` at which `of` is 0, which rises with it. Its values may be endless;
/// no number at all ends the search.
pub(super) fn risen(guess: f64, of: impl Fn(f64) -> f64) -> Result<f64, BurnError> {
    let first = of(guess);
    if first == 0.0 {
        return Ok(guess);
    }
    let (mut low, mut high) = ((guess, first), (guess, first));
    let mut wide = 1e-3;
    while low.1 > 0.0 || high.1 < 0.0 {
        if wide > 0.9 {
            return Err(BurnError::NotSettled);
        }
        if first > 0.0 {
            high = low;
            let p = guess * (1.0 - wide);
            low = (p, of(p));
        } else {
            low = high;
            let p = guess * (1.0 + 4.0 * wide);
            high = (p, of(p));
        }
        wide *= 2.0;
    }
    let mut side = 0;
    for _ in 0..ROUNDS {
        if low.1.is_nan() || high.1.is_nan() {
            return Err(BurnError::NotSettled);
        }
        let straight = (low.0 * high.1 - high.0 * low.1) / (high.1 - low.1);
        // Halved while an end is endless.
        let inside = straight > low.0 && straight < high.0;
        let p = match inside {
            true => straight,
            false => 0.5 * (low.0 + high.0),
        };
        let own = of(p);
        let near = 1e-12 * p;
        let stands = inside && (p - low.0).min(high.0 - p) < near;
        if own == 0.0 || high.0 - low.0 < near || stands {
            return Ok(p);
        }
        // The end that stays counts half the next time.
        if own > 0.0 {
            if side == 1 {
                low.1 *= 0.5;
            }
            (high, side) = ((p, own), 1);
        } else {
            if side == -1 {
                high.1 *= 0.5;
            }
            (low, side) = ((p, own), -1);
        }
    }
    Err(BurnError::NotSettled)
}
