// SPDX-License-Identifier: AGPL-3.0-or-later
//! The law of powers out of a measured flow curve.

use crate::DieError;

/// The line through the logarithms of rate and stress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// MPa·sⁿ.
    pub factor: f64,
    pub exponent: f64,
    /// The largest part a measured stress is off the line.
    pub off: f64,
    /// The rates it was measured at, 1/s.
    pub range: [f64; 2],
}

fn usable(rows: &[[f64; 2]]) -> Result<Vec<[f64; 2]>, DieError> {
    let good = |v: &f64| *v > 0.0 && v.is_finite();
    if rows.len() < 2 || !rows.iter().flatten().all(good) {
        return Err(DieError::Value("the measured flow curve"));
    }
    let mut out = rows.to_vec();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if out.windows(2).any(|w| w[0][0] >= w[1][0]) {
        return Err(DieError::Value("a rate measured twice in the flow curve"));
    }
    Ok(out)
}

/// Of rows of the rate, 1/s, and the stress, MPa.
pub fn fit(rows: &[[f64; 2]]) -> Result<Fit, DieError> {
    let rows = usable(rows)?;
    let n = rows.len() as f64;
    let mean = |i: usize| rows.iter().map(|r| r[i].ln()).sum::<f64>() / n;
    let [x, y] = [mean(0), mean(1)];
    let (mut both, mut wide) = (0.0, 0.0);
    for r in &rows {
        both += (r[0].ln() - x) * (r[1].ln() - y);
        wide += (r[0].ln() - x).powi(2);
    }
    let exponent = both / wide;
    let factor = (y - exponent * x).exp();
    if !(exponent > 0.0) {
        return Err(DieError::Value("a flow curve whose stress does not rise"));
    }
    let off = (rows.iter()).map(|r| (r[1] / (factor * r[0].powf(exponent)) - 1.0).abs());
    Ok(Fit {
        factor,
        exponent,
        off: off.fold(f64::NEG_INFINITY, f64::max),
        range: [rows[0][0], rows[rows.len() - 1][0]],
    })
}

/// A round bore tells the rate `4 Q / (π R³)` of a plain liquid. The true one at the wall
/// is `(3 n + 1) / (4 n)` times that, `n` the slope of the curve there on logarithmic
/// scales (Rabinowitsch).
pub fn true_rates(rows: &[[f64; 2]]) -> Result<Vec<[f64; 2]>, DieError> {
    let rows = usable(rows)?;
    let last = rows.len() - 1;
    let of = |i: usize| {
        let (a, b) = (rows[i.saturating_sub(1)], rows[(i + 1).min(last)]);
        let n = (b[1] / a[1]).ln() / (b[0] / a[0]).ln();
        match n > 0.0 {
            true => Ok([(3.0 * n + 1.0) / (4.0 * n) * rows[i][0], rows[i][1]]),
            false => Err(DieError::Value("a flow curve whose stress does not rise")),
        }
    };
    (0..=last).map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_powers_comes_back() {
        let of = |g: f64| [g, 0.02 * g.powf(0.4)];
        let rows = [of(1000.0), of(10.0), of(100.0)];
        let own = fit(&rows).unwrap();
        assert!((own.factor - 0.02).abs() < 1e-12 && (own.exponent - 0.4).abs() < 1e-12);
        assert!(own.off < 1e-9 && own.range == [10.0, 1000.0]);
        // What a round bore tells of the same melt.
        let told = rows.map(|r| [r[0] / 1.375, r[1]]);
        let own = fit(&true_rates(&told).unwrap()).unwrap();
        assert!((own.factor - 0.02).abs() < 1e-12, "{own:?}");
        assert!(fit(&rows[..1]).is_err());
        assert!(fit(&[[1.0, 2.0], [2.0, 1.0]]).is_err());
    }
}
