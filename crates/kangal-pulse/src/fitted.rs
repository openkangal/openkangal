// SPDX-License-Identifier: AGPL-3.0-or-later
//! A permittivity over a band as a few parts that follow the field late: what a run over
//! time can take of a loss that is nearly even.

use crate::Rest;

/// Frequencies the parts are held against.
const POINTS: usize = 41;
/// The outer parts turn at this factor outside of the band.
const OUTSIDE: f64 = 2.0;
/// Further from the law, over its size, the parts are refused.
const OFF: f64 = 5e-3;
/// Smaller shares of all parts together are none.
const ROUNDING: f64 = 1e-9;

/// The equations `a x = b`, rows by place; `None` when they have no single answer.
fn solved(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n).max_by(|i, j| a[*i][c].abs().total_cmp(&a[*j][c].abs()))?;
        if !(a[p][c].abs() > 0.0) {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..n {
            let by = a[r][c] / a[c][c];
            for k in c..n {
                a[r][k] -= by * a[c][k];
            }
            b[r] -= by * b[c];
        }
    }
    for c in (0..n).rev() {
        let sum: f64 = (c + 1..n).map(|k| a[c][k] * b[k]).sum();
        b[c] = (b[c] - sum) / a[c][c];
    }
    Some(b)
}

/// The permittivity far above and the late parts that come closest to `law`, which gives
/// the real and the imaginary part at a frequency in Hz, over `band`. Three parts for a
/// band up to a factor of ten, one more for each further ten. `None` when they miss it by
/// more than half a percent or one of them would give power.
pub fn fitted(band: [f64; 2], law: impl Fn(f64) -> [f64; 2]) -> Option<(f64, Vec<Rest>)> {
    let tens = (band[1] / band[0]).log10();
    if !(tens > 0.0 && tens < 6.0) {
        return None;
    }
    let count = 3 + (tens - 1.0 - 1e-9).ceil().max(0.0) as usize;
    let (low, high) = (band[0] / OUTSIDE, band[1] * OUTSIDE);
    let at: Vec<f64> = (0..count)
        .map(|k| low * (high / low).powf(k as f64 / (count - 1) as f64))
        .collect();
    // Of each part and of the even rest, real and imaginary.
    let row = |f: f64| {
        let mut out: Vec<[f64; 2]> = (at.iter())
            .map(|a| {
                let x = f / a;
                [1.0 / (1.0 + x * x), -x / (1.0 + x * x)]
            })
            .collect();
        out.push([1.0, 0.0]);
        out
    };
    let points: Vec<f64> = (0..POINTS)
        .map(|k| band[0] * (band[1] / band[0]).powf(k as f64 / (POINTS - 1) as f64))
        .collect();
    let n = count + 1;
    let (mut a, mut b) = (vec![vec![0.0; n]; n], vec![0.0; n]);
    for f in &points {
        let (own, wanted) = (row(*f), law(*f));
        for i in 0..n {
            for part in 0..2 {
                b[i] += own[i][part] * wanted[part];
                for j in 0..n {
                    a[i][j] += own[i][part] * own[j][part];
                }
            }
        }
    }
    let mut x = solved(a, b)?;
    // A part that is not needed comes out as rounding, on either side of 0.
    let whole: f64 = x.iter().map(|v| v.abs()).sum();
    for v in x.iter_mut().filter(|v| v.abs() < ROUNDING * whole) {
        *v = 0.0;
    }
    let misses = |f: &f64| {
        let (own, wanted) = (row(*f), law(*f));
        let got = [0, 1].map(|p| own.iter().zip(&x).map(|(o, x)| o[p] * x).sum::<f64>());
        (got[0] - wanted[0]).hypot(got[1] - wanted[1]) > OFF * wanted[0].hypot(wanted[1])
    };
    let sound = x.iter().all(|v| *v >= 0.0 && v.is_finite());
    if !sound || points.iter().any(misses) {
        return None;
    }
    let rests = at.iter().zip(&x).map(|(at, share)| Rest {
        share: *share,
        at: *at,
    });
    Some((x[count], rests.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_part_is_found_again() {
        // One that turns where a part stands: the middle of 1 to 9 GHz.
        let law = |f: f64| {
            let x = f / 3e9;
            [2.0 + 3.0 / (1.0 + x * x), -3.0 * x / (1.0 + x * x)]
        };
        let (end, rests) = fitted([1e9, 9e9], law).unwrap();
        assert!((end - 2.0).abs() < 1e-6 && rests.len() == 3, "{end}");
        assert!((rests[1].share - 3.0).abs() < 1e-6, "{rests:?}");
        // A part that gives power is none.
        assert!(fitted([1e9, 9e9], |_| [2.0, 0.1]).is_none());
    }
}
