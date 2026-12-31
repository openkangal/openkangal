// SPDX-License-Identifier: AGPL-3.0-or-later
//! A linear system from its input and output at even beats:
//! `y + a1 y1 + ... + an yn = b1 u(d) + ... + bn u(d+n-1)`, `d` beats late.
//!
//! Noise in the output pulls plain least squares always to the same side. So
//! the system that was found is run on the input alone, and its output, which
//! has no noise, takes one of the two places of the measured one; some rounds
//! of that (Ljung; tried, not proven).

use kangal_calibrate::least::squares;
use serde::{Deserialize, Serialize};

/// Rounds with a helper, and orders that are tried.
const ROUNDS: usize = 6;
const MOST_ORDER: usize = 6;
/// A smaller order is taken when it fits as well but for this, %.
const AS_WELL: f64 = 1.0;
const LONGEST: usize = 1_000_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// `a1 ... an` and `b1 ... bn`.
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    /// Beats from the input to its first effect.
    pub late: usize,
    /// Taken off input and output first.
    pub means: [f64; 2],
    /// `100 (1 - |y - s| / |y - mean|)` over the last third, which the choice
    /// of the order did not see.
    pub fit: f64,
    /// Real and imaginary part.
    pub poles: Vec<[f64; 2]>,
    /// The output of the system on the input alone.
    pub run: Vec<f64>,
}

impl Found {
    /// The time number of each pole, s: `-T / ln |z|`; `None`: it does not
    /// fade.
    pub fn times(&self, beat: f64) -> Vec<Option<f64>> {
        let one = |[re, im]: &[f64; 2]| {
            let size = re.hypot(*im);
            (size < 1.0).then(|| if size > 0.0 { -beat / size.ln() } else { 0.0 })
        };
        self.poles.iter().map(one).collect()
    }
}

/// `order` as asked, or the smallest that fits as well as the best.
pub fn find(u: &[f64], y: &[f64], order: Option<usize>, late: usize) -> Result<Found, String> {
    let count = u.len();
    let is_good = |all: &[f64]| all.iter().all(|v| v.is_finite());
    if y.len() != count || !is_good(u) || !is_good(y) || count > LONGEST {
        return Err("input and output need one number each at every beat".into());
    }
    let most = order.unwrap_or(MOST_ORDER).max(1);
    if order.is_some_and(|o| !(1..=MOST_ORDER).contains(&o)) {
        return Err(format!("an order lies between 1 and {MOST_ORDER}"));
    }
    if count < 10 * (2 * most + late) {
        return Err(format!(
            "{count} beats are too few: take {} or more",
            10 * (2 * most + late)
        ));
    }
    let mean = |all: &[f64]| all.iter().sum::<f64>() / count as f64;
    let means = [mean(u), mean(y)];
    let u: Vec<f64> = u.iter().map(|v| v - means[0]).collect();
    let y: Vec<f64> = y.iter().map(|v| v - means[1]).collect();
    let seen = 2 * count / 3;
    let judged = |n: usize| -> Option<f64> {
        let [a, b] = coefficients(&u[..seen], &y[..seen], n, late)?;
        let run = run(&a, &b, late, &u);
        Some(fit(&y[seen..], &run[seen..]))
    };
    let tried: Vec<(usize, f64)> = match order {
        Some(n) => judged(n).map(|f| (n, f)).into_iter().collect(),
        None => (1..=MOST_ORDER)
            .filter_map(|n| Some((n, judged(n)?)))
            .collect(),
    };
    let best = tried.iter().map(|t| t.1).fold(f64::NEG_INFINITY, f64::max);
    let own = tried.iter().find(|t| t.1 >= best - AS_WELL);
    let quiet = "the input is too quiet for this order: let it move more, or take a lower order";
    let Some((n, fit)) = own.copied() else {
        return Err(quiet.into());
    };
    let Some([a, b]) = coefficients(&u, &y, n, late) else {
        return Err(quiet.into());
    };
    let mut run = run(&a, &b, late, &u);
    run.iter_mut().for_each(|v| *v += means[1]);
    Ok(Found {
        poles: roots(&a),
        a,
        b,
        late,
        means,
        fit,
        run,
    })
}

/// A value `back` beats before `k`; 0 before the first.
fn at(all: &[f64], k: usize, back: usize) -> f64 {
    k.checked_sub(back).map_or(0.0, |i| all[i])
}

/// The numbers before `a` and `b` in the equation of beat `k`.
fn row(y: &[f64], u: &[f64], k: usize, n: usize, late: usize) -> Vec<f64> {
    let of_y = (1..=n).map(|i| -at(y, k, i));
    of_y.chain((0..n).map(|j| at(u, k, late + j))).collect()
}

fn coefficients(u: &[f64], y: &[f64], n: usize, late: usize) -> Option<[Vec<f64>; 2]> {
    let first = n.max(late + n - 1);
    let rows: Vec<Vec<f64>> = (first..y.len()).map(|k| row(y, u, k, n, late)).collect();
    let split = |x: Vec<f64>| {
        let (a, b) = x.split_at(n);
        [steady(a.to_vec()), b.to_vec()]
    };
    let mut own = split(squares(&rows, &y[first..])?);
    for _ in 0..ROUNDS {
        let helper = run(&own[0], &own[1], late, u);
        let mut sums = vec![vec![0.0; 2 * n]; 2 * n];
        let mut right = vec![0.0; 2 * n];
        for (k, measured) in (first..y.len()).zip(&rows) {
            for (i, q) in row(&helper, u, k, n, late).into_iter().enumerate() {
                right[i] += q * y[k];
                sums[i]
                    .iter_mut()
                    .zip(measured)
                    .for_each(|(s, m)| *s += q * m);
            }
        }
        match squares(&sums, &right) {
            Some(x) if x.iter().all(|v| v.is_finite()) => own = split(x),
            // The helper is as poor as the input: the last one stays.
            _ => break,
        }
    }
    Some(own)
}

/// The output of a system on `u` alone, from rest.
fn run(a: &[f64], b: &[f64], late: usize, u: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(u.len());
    for k in 0..u.len() {
        let of_y = a.iter().enumerate().map(|(i, a)| -a * at(&out, k, i + 1));
        let of_u = b.iter().enumerate().map(|(j, b)| b * at(u, k, late + j));
        let own = of_y.sum::<f64>() + of_u.sum::<f64>();
        out.push(own);
    }
    out
}

fn fit(y: &[f64], s: &[f64]) -> f64 {
    let mean = y.iter().sum::<f64>() / y.len().max(1) as f64;
    let off: f64 = y.iter().zip(s).map(|(y, s)| (y - s).powi(2)).sum();
    let all: f64 = y.iter().map(|y| (y - mean).powi(2)).sum();
    match all > 0.0 {
        true => 100.0 * (1.0 - (off / all).sqrt()),
        false => 0.0,
    }
}

fn times([a, b]: [f64; 2], [c, d]: [f64; 2]) -> [f64; 2] {
    [a * c - b * d, a * d + b * c]
}

/// Of `z^n + a1 z^(n-1) + ... + an`, all together (Durand and Kerner).
fn roots(a: &[f64]) -> Vec<[f64; 2]> {
    let n = a.len();
    let far = 1.0 + a.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    let begin = |i: usize| {
        let (s, c) = (0.4 + std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
        [0.7 * far * c, 0.7 * far * s]
    };
    let mut z: Vec<[f64; 2]> = (0..n).map(begin).collect();
    for _ in 0..500 {
        let mut moved = 0.0_f64;
        for i in 0..n {
            let mut value = [1.0, 0.0];
            for c in a {
                value = times(value, z[i]);
                value[0] += c;
            }
            let mut under = [1.0, 0.0];
            for j in (0..n).filter(|j| *j != i) {
                under = times(under, [z[i][0] - z[j][0], z[i][1] - z[j][1]]);
            }
            let size = under[0] * under[0] + under[1] * under[1];
            if size == 0.0 {
                continue;
            }
            let by = times(value, [under[0] / size, -under[1] / size]);
            z[i] = [z[i][0] - by[0], z[i][1] - by[1]];
            moved = moved.max(by[0].hypot(by[1]));
        }
        if moved < 1e-15 * far {
            break;
        }
    }
    z
}

/// The same system with every pole that grows mirrored into the circle.
fn steady(a: Vec<f64>) -> Vec<f64> {
    let z = roots(&a);
    if !z.iter().any(|z| z[0].hypot(z[1]) >= 1.0) {
        return a;
    }
    let mut all = vec![[1.0, 0.0]];
    for [re, im] in z {
        let square = re * re + im * im;
        let own = match square >= 1.0 {
            // On the circle itself it is drawn in a little.
            true => [0.999 * re / square, 0.999 * im / square],
            false => [re, im],
        };
        let mut next = all.clone();
        next.push([0.0; 2]);
        for (i, c) in all.iter().enumerate() {
            let by = times(*c, own);
            next[i + 1][0] -= by[0];
            next[i + 1][1] -= by[1];
        }
        all = next;
    }
    all[1..].iter().map(|c| c[0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pole_that_grows_is_mirrored() {
        // (z - 2)(z - 0.5) becomes (z - 0.4995)(z - 0.5).
        let own = steady(vec![-2.5, 1.0]);
        assert!(
            (own[0] + 0.9995).abs() < 1e-9 && (own[1] - 0.24975).abs() < 1e-9,
            "{own:?}"
        );
        let mut z = roots(&[-1.5, 0.7]);
        z.sort_by(|a, b| a[1].total_cmp(&b[1]));
        assert!((z[1][0] - 0.75).abs() < 1e-12);
        assert!((z[1][1] - 0.1375f64.sqrt()).abs() < 1e-12);
    }
}
