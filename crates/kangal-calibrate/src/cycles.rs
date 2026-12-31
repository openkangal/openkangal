// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settled loops of a metal under cycles of strain, as the law whose yield
//! surface drifts (Chaboche 1986): the half swing of the stress is
//! `first + sum of C / g tanh(g e)` over the half swing `e` of the plastic
//! strain.

use crate::fit::{ends, CalibrationError, Curve, Fit};
use crate::least::{left, not_negative};
use crate::score::{chosen, score};
use crate::search::lowest;

/// The most parts of the middle.
pub const MOST: usize = 3;
/// Rates that are tried for the parts.
const TRIED: usize = 12;

/// The law of the settled loops.
#[derive(Clone, Debug, PartialEq)]
pub struct Loops {
    /// Half the width of the elastic range, MPa.
    pub first: f64,
    /// `[C in MPa, g]`, the fastest first.
    pub middles: Vec<[f64; 2]>,
}

impl Loops {
    /// The half swing of the stress at the half swing `e` of plastic strain.
    pub fn at(&self, e: f64) -> f64 {
        let own = |[c, g]: &[f64; 2]| c / g * (g * e).tanh();
        self.first + self.middles.iter().map(own).sum::<f64>()
    }
}

/// `first`, then the end `C / g` of each part, for given rates.
fn solved(points: &[[f64; 2]], rates: &[f64]) -> Option<(f64, Vec<f64>)> {
    let row = |p: &[f64; 2]| {
        let own = rates.iter().map(|g| (g * p[0]).tanh());
        std::iter::once(1.0).chain(own).collect::<Vec<f64>>()
    };
    let rows: Vec<Vec<f64>> = points.iter().map(row).collect();
    let values: Vec<f64> = points.iter().map(|p| p[1]).collect();
    let x = not_negative(&rows, &values)?;
    Some((left(&rows, &values, &x), x))
}

/// The best rates for `count` parts, and what is left.
fn of(points: &[[f64; 2]], count: usize, range: [f64; 2]) -> Option<(f64, Vec<f64>)> {
    let rate = |k: usize| range[0] * (range[1] / range[0]).powf(k as f64 / (TRIED - 1) as f64);
    let mut best: Option<(f64, Vec<f64>)> = None;
    // Every choice of `count` rates out of those tried.
    for choice in (0u32..1 << TRIED).filter(|c| c.count_ones() as usize == count) {
        let rates: Vec<f64> = (0..TRIED)
            .filter(|k| choice >> k & 1 == 1)
            .map(rate)
            .collect();
        let Some((off, _)) = solved(points, &rates) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, rates));
        }
    }
    let start: Vec<f64> = best?.1.iter().map(|g| g.ln()).collect();
    let rates = |x: &[f64]| x.iter().map(|v| v.exp()).collect::<Vec<f64>>();
    let within = |g: &f64| *g >= 0.1 * range[0] && *g <= 10.0 * range[1];
    let (x, off) = lowest(&start, &vec![0.2; count], |x| {
        let rates = rates(x);
        match rates.iter().all(within) {
            true => solved(points, &rates).map_or(f64::INFINITY, |s| s.0),
            false => f64::INFINITY,
        }
    });
    off.is_finite().then(|| (off, rates(&x)))
}

/// Fits the law to points `[half swing of the plastic strain, half swing of
/// the stress in MPa]`, one of each settled loop.
pub fn fit(points: &[[f64; 2]], name: &str) -> Result<Fit<Loops>, CalibrationError> {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if points.len() < 3 {
        return Err(CalibrationError::TooFew {
            needed: 3,
            given: points.len(),
        });
    }
    let above = |p: &[f64; 2]| p.iter().all(|v| *v > 0.0 && v.is_finite());
    if !points.iter().all(above) {
        return Err(CalibrationError::Input(
            "half swings of the plastic strain and of the stress have to be above zero",
        ));
    }
    let (least, most) = ends(&points);
    if most < 1.5 * least {
        return Err(CalibrationError::Missing(
            "the largest loop has to be well above the smallest one",
        ));
    }
    // Below the first rate a part is a straight line over the loops, above
    // the last one a step before the first.
    let range = [0.3 / most, 5.0 / least];
    let tried: Vec<(f64, Vec<f64>)> = (1..=MOST)
        .filter(|n| 1 + 2 * n <= points.len())
        .filter_map(|n| of(&points, n, range))
        .collect();
    // With three loops only one part can be told, and nothing scores it.
    let scores: Option<Vec<(f64, usize)>> = (tried.iter())
        .map(|(off, rates)| {
            let constants = 1 + 2 * rates.len();
            Some((score(*off, points.len(), constants)?, constants))
        })
        .take_while(Option::is_some)
        .collect();
    let scores = scores.unwrap_or_default();
    let at = chosen(&scores).unwrap_or(0);
    let none = CalibrationError::NoFit("no law of drifting yield follows these loops");
    let rates = &tried.get(at).ok_or(none.clone())?.1;
    let x = solved(&points, rates).ok_or(none.clone())?.1;
    if x[0] <= 0.0 {
        return Err(CalibrationError::NoFit(
            "the loops leave no elastic range: add smaller ones",
        ));
    }
    let parts = rates.iter().zip(&x[1..]).filter(|p| *p.1 > 0.0);
    let mut middles: Vec<[f64; 2]> = parts.map(|(g, end)| [end * g, *g]).collect();
    if middles.is_empty() {
        return Err(none);
    }
    middles.sort_by(|a, b| b[1].total_cmp(&a[1]));
    let law = Loops {
        first: x[0],
        middles,
    };
    let measured = vec![Curve {
        name: name.to_owned(),
        points,
    }];
    let out = Fit::judged(law, measured, |law, _, e| law.at(e));
    Ok(out.note(
        "Drift not measured: loops without a mean stress say nothing of how far the metal drifts \
         under one. Compare a test with a mean stress and change the smallest forgetting by it.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_parts_come_back() {
        let law = Loops {
            first: 200.0,
            middles: vec![[60_000.0, 600.0], [8_000.0, 50.0]],
        };
        // 100 tanh(2.4) + 160 tanh(0.2).
        assert!((law.at(0.004) - 200.0 - 129.947_537_005).abs() < 1e-8);
        let swings = [2e-4, 5e-4, 1e-3, 2e-3, 4e-3, 7e-3, 1e-2, 1.5e-2, 2e-2, 3e-2];
        let points = swings.map(|e| [e, law.at(e)]);
        let found = fit(&points, "loops").unwrap();
        assert!(found.most_off < 1e-3, "{}", found.most_off);
        assert!(found.law.middles.len() >= 2);
        for e in [3e-4, 3e-3, 1.2e-2] {
            assert!((found.law.at(e) / law.at(e) - 1.0).abs() < 2e-3);
        }
        assert!(fit(&points[..2], "loops").is_err());
    }
}
