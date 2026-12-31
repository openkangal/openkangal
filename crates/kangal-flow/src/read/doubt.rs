// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a number that was followed over the rounds is worth: where it creeps to, how far a
//! mean of it can be off though its values hang together, and the mean of one that swings.
//!
//! The mean of n values that depend on each other is surer than one of them but by far less
//! than for n that do not: neighbours are joined in pairs until what is left no longer
//! remembers its neighbour, and the spread of those batches counts.

/// Fewer batches than this do not tell their own spread.
const FEWEST_BATCHES: usize = 16;
/// Batches with less than this in common with their neighbours stand by themselves.
const APART: f64 = 0.1;
/// Steps from third to third that shrink by less than this lead nowhere yet.
const SHRINKS: f64 = 0.95;
/// Heights a number has to go through before it is said to swing for ever.
const PERIODS: f64 = 5.0;

/// A number as the rounds tell it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    pub value: f64,
    /// How far it may be off, by the rounds alone: the cells add their own error.
    pub doubt: f64,
    /// It goes up and down for ever by this much on both sides of `value`.
    pub swings: Option<f64>,
}

/// `every`: rounds from height to height, of a number that swings.
pub(super) fn told(v: &[f64], every: Option<f64>) -> Told {
    if let Some(t) = every.and_then(|every| swinging(v, every)) {
        return t;
    }
    let (last, to_go, off) = creeping(v);
    // Too few that stand by themselves: then it may be anywhere it has been.
    let noise = doubt_of_mean(&off).map_or_else(|| range(&off), |e| 2.0 * e);
    Told {
        value: last,
        doubt: to_go.abs() + noise,
        swings: None,
    }
}

/// Over whole periods, the last ones; `None` when there are too few.
fn swinging(v: &[f64], every: f64) -> Option<Told> {
    let periods = (v.len() as f64 / every).floor();
    if periods.is_nan() || periods < PERIODS {
        return None;
    }
    let of = |periods: f64| v.len() - ((periods * every).round() as usize).min(v.len());
    let whole = &v[of(periods)..];
    let half = &v[of((0.5 * periods).floor())..];
    Some(Told {
        value: mean(whole),
        doubt: 2.0 * (mean(half) - mean(whole)).abs(),
        swings: Some(0.5 * range(whole)),
    })
}

/// The mean of the last third, how far it still has to go if its steps from third to third
/// go on shrinking alike, and what the values are off that way.
fn creeping(v: &[f64]) -> (f64, f64, Vec<f64>) {
    let third = v.len() / 3;
    if third == 0 {
        return (v.last().copied().unwrap_or(0.0), 0.0, vec![0.0; v.len()]);
    }
    let v = &v[v.len() - 3 * third..];
    let [m1, m2, m3] = [0, 1, 2].map(|k| mean(&v[k * third..(k + 1) * third]));
    let shrinks = (m3 - m2) / (m2 - m1);
    // Neither to and fro nor two equal means are a way.
    if !(shrinks > 0.0 && shrinks.is_finite()) {
        let all = mean(v);
        return (m3, 0.0, v.iter().map(|v| v - all).collect());
    }
    let held = shrinks.min(SHRINKS);
    let to_go = (m3 - m2) * held / (1.0 - held);
    if shrinks > SHRINKS {
        let all = mean(v);
        return (m3, to_go, v.iter().map(|v| v - all).collect());
    }
    // a + b k^i through the three means.
    let k = shrinks.powf(1.0 / third as f64);
    let end = m3 + to_go;
    let first = (0..third).map(|i| k.powi(i as i32)).sum::<f64>() / third as f64;
    let b = (m1 - end) / first;
    let off = (v.iter().enumerate())
        .map(|(i, v)| v - end - b * k.powi(i as i32))
        .collect();
    (m3, to_go, off)
}

/// The standard error of the mean of `v`, values at even steps; `None` when the values hang together for so long
/// that there are too few of them.
pub fn doubt_of_mean(v: &[f64]) -> Option<f64> {
    let mut y = v.to_vec();
    while y.len() >= FEWEST_BATCHES {
        let middle = mean(&y);
        let off = |i: usize| y[i] - middle;
        let own: f64 = (0..y.len()).map(|i| off(i) * off(i)).sum();
        let beside: f64 = (1..y.len()).map(|i| off(i - 1) * off(i)).sum();
        // Values that are all alike to rounding.
        if own <= (1e-14 * middle).powi(2) * y.len() as f64 {
            return Some(0.0);
        }
        if beside / own < APART {
            let k = y.len() as f64;
            return Some(((own + 2.0 * beside.max(0.0)) / ((k - 1.0) * (k - 2.0))).sqrt());
        }
        // The newest count: an odd one is left out at the start.
        let odd = y.len() % 2;
        y = y[odd..]
            .chunks_exact(2)
            .map(|p| 0.5 * (p[0] + p[1]))
            .collect();
    }
    None
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// Highest less lowest; not a number when one of them is none.
fn range(v: &[f64]) -> f64 {
    let low = v.iter().copied().fold(f64::INFINITY, f64::min);
    let high = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    match v.iter().any(|v| v.is_nan()) {
        true => f64::NAN,
        false => high - low,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Even chances from 0 to 1 after a counter: the same on every computer.
    fn chance(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Each value keeps the part `f` of the one before; mean 0, spread 1.
    fn series(f: f64, n: usize, seed: &mut u64) -> Vec<f64> {
        let mut normal = || {
            let (a, b) = (1.0 - chance(seed), chance(seed));
            (-2.0 * a.ln()).sqrt() * (TAU * b).cos()
        };
        let mut x = normal();
        (0..n)
            .map(|_| {
                x = f * x + (1.0 - f * f).sqrt() * normal();
                x
            })
            .collect()
    }

    /// Against the sum of what all pairs have in common: 0.06803 for f = 0.9, n = 4096.
    #[test]
    fn a_mean_of_values_that_hang_together_knows_its_doubt() {
        let (f, n) = (0.9_f64, 4096);
        let own = n as f64;
        let pairs = 2.0 * f * (1.0 - f.powi(n)) / (own * (1.0 - f).powi(2));
        let exact = (((1.0 + f) / (1.0 - f) - pairs) / own).sqrt();
        assert!((exact - 0.06803).abs() < 1e-5, "{exact}");
        let mut seed = 1;
        let mut found = Vec::new();
        let (mut within, mut untold) = (0, 0);
        for _ in 0..300 {
            let v = series(f, n as usize, &mut seed);
            // Batches can hang together by chance down to the last count: that is not told. The
            // same worked out apart, over 6000 series: 6.5 % of them, so 20 of 300 and no more
            // than 33; and of those told 94.5 % within twice the doubt.
            let Some(e) = doubt_of_mean(&v) else {
                untold += 1;
                continue;
            };
            within += usize::from(mean(&v).abs() < 2.0 * e);
            found.push(e);
        }
        found.sort_by(f64::total_cmp);
        assert!(untold <= 33, "{untold} of 300");
        let median = found[found.len() / 2];
        assert!((median / exact - 1.0).abs() < 0.1, "{median}");
        let share = within as f64 / found.len() as f64;
        assert!((0.9..=0.98).contains(&share), "{share}");
    }

    #[test]
    fn a_number_that_creeps_tells_where_to() {
        let v: Vec<f64> = (0..900)
            .map(|m| 2.0 - 0.1 * (-f64::from(m) / 300.0).exp())
            .collect();
        let (last, to_go, off) = creeping(&v);
        assert!((last + to_go - 2.0).abs() < 1e-12, "{}", last + to_go);
        assert!(range(&off) < 1e-12);
        let t = told(&v, None);
        assert!((t.value + t.doubt - 2.0).abs() < 1e-9, "{t:?}");
        // A straight way leads nowhere yet.
        let up: Vec<f64> = (0..900).map(f64::from).collect();
        assert!(told(&up, None).doubt > 300.0);
    }

    #[test]
    fn a_number_that_swings_tells_its_mean() {
        let v: Vec<f64> = (0..600)
            .map(|m| 2.0 + 0.4 * (TAU * f64::from(m) / 50.0 + 0.3).sin())
            .collect();
        let t = told(&v, Some(50.0));
        assert!((t.value - 2.0).abs() < 1e-9 && t.doubt < 1e-9, "{t:?}");
        assert!((t.swings.unwrap() - 0.39996).abs() < 1e-5, "{t:?}");
        assert_eq!(told(&v, Some(200.0)).swings, None, "too few periods");
    }

    #[test]
    fn nothing_moving_has_no_doubt_and_no_number_is_no_answer() {
        assert_eq!(told(&[3.0; 300], None).doubt, 0.0);
        let mut v = vec![3.0; 300];
        v[299] = f64::NAN;
        assert!(told(&v, None).doubt.is_nan());
    }
}
