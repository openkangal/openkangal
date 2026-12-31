// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unknown inputs found back from measured values: those whose computed
//! values miss the measured ones least, by squares (Levenberg 1944; Marquardt
//! 1963), from several starts. It says how sure each of them is, and which of
//! them the measured values cannot tell (docs/design/parameter-study.md,
//! "Found back").

use crate::random::Random;
use crate::sampling::spread;
use crate::scatter::within_95;
use crate::trust::columns::{dot, Span};

/// Step for the slopes, as a part of a range.
const STEP: f64 = 1e-4;
const ROUNDS: usize = 200;
/// The search ends when no input moves by more than this part of its range.
const STILL: f64 = 1e-10;
/// Starts for each unknown, beside the middle.
const STARTS: usize = 6;
/// Of what an input does to the values so much, by squares, must be its own.
const OWN: f64 = 1e-6;
/// Nearer to an end than this part of the range is at the end.
const AT_END: f64 = 1e-6;
/// Another place that misses by not more than this much more is as good.
const AS_GOOD: f64 = 1.1;
/// Beyond this part of a range two places are not the same.
const APART: f64 = 0.02;

/// Why nothing was found.
#[derive(Clone, Debug, PartialEq)]
pub enum NotFound {
    NoInput,
    /// So many measured values are needed at least.
    TooFew {
        needed: usize,
    },
    /// The values cannot be computed in the middle of the ranges.
    NoValue,
}

/// What was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Back {
    pub at: Vec<f64>,
    /// The true ones lie so far to each side in 95 of 100 cases, when only
    /// chance is in the misses. None: as many unknowns as measured values, or
    /// it cannot be told.
    pub sure: Vec<Option<f64>>,
    /// The root of the mean square of what is missed.
    pub missed: f64,
    /// Unknowns that the measured values do not tell, alone or from another.
    pub untold: Vec<usize>,
    /// Unknowns that stand at an end of their range: the true one may lie
    /// beyond it.
    pub at_end: Vec<usize>,
    /// Other places that miss about as little.
    pub others: Vec<Vec<f64>>,
}

struct Search<'a> {
    ranges: &'a [[f64; 2]],
    misses: &'a mut dyn FnMut(&[f64]) -> Option<Vec<f64>>,
}

/// A place, what it misses, and the sum of the squares.
#[derive(Clone)]
struct Place {
    parts: Vec<f64>,
    misses: Vec<f64>,
    sum: f64,
}

/// Solves the symmetric `a x = b` of `n` rows by Cholesky; none: singular.
fn solved(a: &[f64], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut l = vec![0.0; n * n];
    let mut x = b.to_vec();
    for r in 0..n {
        for c in 0..=r {
            let known: f64 = (0..c).map(|k| l[r * n + k] * l[c * n + k]).sum();
            let v = a[r * n + c] - known;
            if r != c {
                l[r * n + c] = v / l[c * n + c];
            } else if v > 0.0 && v.is_finite() {
                l[r * n + r] = v.sqrt();
            } else {
                return None;
            }
        }
        let known: f64 = (0..r).map(|c| l[r * n + c] * x[c]).sum();
        x[r] = (x[r] - known) / l[r * n + r];
    }
    for r in (0..n).rev() {
        let known: f64 = (r + 1..n).map(|c| l[c * n + r] * x[c]).sum();
        x[r] = (x[r] - known) / l[r * n + r];
    }
    Some(x)
}

impl Search<'_> {
    fn values(&self, parts: &[f64]) -> Vec<f64> {
        let both = self.ranges.iter().zip(parts);
        both.map(|([low, high], p)| low + (high - low) * p)
            .collect()
    }

    fn place(&mut self, parts: Vec<f64>) -> Option<Place> {
        let values = self.values(&parts);
        let misses = (self.misses)(&values)?;
        let sum = dot(&misses, &misses);
        sum.is_finite().then_some(Place { parts, misses, sum })
    }

    /// How the misses change with each unknown, a column for each.
    fn slopes(&mut self, here: &Place) -> Option<Vec<Vec<f64>>> {
        let mut out = Vec::with_capacity(here.parts.len());
        for i in 0..here.parts.len() {
            let mut beside = |by: f64| {
                let mut parts = here.parts.clone();
                parts[i] = (parts[i] + by).clamp(0.0, 1.0);
                let apart = parts[i];
                self.place(parts).map(|p| (apart, p.misses))
            };
            let ((a, low), (b, high)) = (beside(-STEP)?, beside(STEP)?);
            let both = low.iter().zip(&high);
            out.push(both.map(|(l, h)| (h - l) / (b - a)).collect());
        }
        Some(out)
    }

    /// From `here` to the least misses near it.
    fn down(&mut self, mut here: Place) -> Option<(Place, Vec<Vec<f64>>)> {
        let mut damped = 1e-3;
        let mut slopes = self.slopes(&here)?;
        for _ in 0..ROUNDS {
            let pull: Vec<f64> = slopes.iter().map(|s| -dot(s, &here.misses)).collect();
            // One at an end that wants to go beyond it stays there.
            let is_free = |i: &usize| {
                let (p, g) = (here.parts[*i], pull[*i]);
                !(p <= 0.0 && g < 0.0 || p >= 1.0 && g > 0.0)
            };
            let free: Vec<usize> = (0..pull.len()).filter(is_free).collect();
            let largest = free.iter().map(|i| dot(&slopes[*i], &slopes[*i]));
            let largest = largest.fold(0.0, f64::max);
            if !(largest > 0.0) || here.sum == 0.0 {
                break;
            }
            let mut a: Vec<f64> = Vec::with_capacity(free.len() * free.len());
            for i in &free {
                for j in &free {
                    let own = dot(&slopes[*i], &slopes[*j]);
                    // An unknown that does nothing must not stop the others.
                    let more = damped * own.max(1e-12 * largest);
                    a.push(own + if i == j { more } else { 0.0 });
                }
            }
            let b: Vec<f64> = free.iter().map(|i| pull[*i]).collect();
            let step = solved(&a, &b);
            let next = step.and_then(|step| {
                let mut parts = here.parts.clone();
                for (i, s) in free.iter().zip(step) {
                    parts[*i] = (parts[*i] + s).clamp(0.0, 1.0);
                }
                self.place(parts)
            });
            match next {
                Some(next) if next.sum < here.sum => {
                    let moved = next.parts.iter().zip(&here.parts);
                    let is_still = moved.into_iter().all(|(a, b)| (a - b).abs() < STILL);
                    here = next;
                    slopes = self.slopes(&here)?;
                    damped = (damped * 0.1).max(1e-12);
                    if is_still {
                        break;
                    }
                }
                _ => {
                    damped *= 10.0;
                    if damped > 1e12 {
                        break;
                    }
                }
            }
        }
        Some((here, slopes))
    }
}

/// The unknowns that `slopes`, a column for each, cannot tell.
fn untold(slopes: &[Vec<f64>]) -> Vec<usize> {
    let sizes: Vec<f64> = slopes.iter().map(|s| dot(s, s)).collect();
    let largest = sizes.iter().copied().fold(0.0, f64::max);
    let is_untold = |i: &usize| {
        let others = slopes.iter().enumerate().filter(|(n, _)| n != i);
        let others: Vec<Vec<f64>> = others.map(|(_, s)| s.clone()).collect();
        !(sizes[*i] > 1e-16 * largest) || Span::of(&others).beside(&slopes[*i]) < OWN
    };
    (0..slopes.len()).filter(is_untold).collect()
}

/// The unknowns within their `ranges` (from the least to the largest value)
/// for which `misses` is least by squares: for some values of the unknowns
/// what is computed less what was measured, each over how far it may be off.
/// `count`: how many of them there are.
pub fn found_back(
    ranges: &[[f64; 2]],
    count: usize,
    misses: &mut dyn FnMut(&[f64]) -> Option<Vec<f64>>,
) -> Result<Back, NotFound> {
    let dims = ranges.len();
    if dims == 0 {
        return Err(NotFound::NoInput);
    }
    if count < dims {
        return Err(NotFound::TooFew { needed: dims });
    }
    let mut search = Search { ranges, misses };
    let mut starts = vec![vec![0.5; dims]];
    starts.extend(spread(STARTS * dims, dims, &[], &mut Random::new(1)));
    let mut found: Vec<(Place, Vec<Vec<f64>>)> = Vec::new();
    for start in starts {
        let start = search.place(start);
        found.extend(start.and_then(|s| search.down(s)));
    }
    found.sort_by(|a, b| a.0.sum.total_cmp(&b.0.sum));
    let Some((best, slopes)) = found.first().cloned() else {
        return Err(NotFound::NoValue);
    };
    let untold = untold(&slopes);
    let left = count - dims;
    let mut sure = vec![None; dims];
    if left > 0 && untold.is_empty() {
        let each = best.sum / left as f64 * within_95(left).powi(2);
        let all = slopes
            .iter()
            .flat_map(|a| slopes.iter().map(move |b| dot(a, b)));
        let all: Vec<f64> = all.collect();
        for (i, own) in sure.iter_mut().enumerate() {
            let mut one = vec![0.0; dims];
            one[i] = 1.0;
            let [low, high] = ranges[i];
            let part = solved(&all, &one).map(|x| (each * x[i]).sqrt());
            *own = part.map(|p| p * (high - low));
        }
    }
    let mut others: Vec<&Place> = Vec::new();
    // What rounding alone leaves is no difference.
    let little = 1e-12 * count as f64;
    let is_good = |p: &Place| p.sum <= AS_GOOD * AS_GOOD * best.sum + little;
    for (p, _) in found.iter().skip(1).filter(|f| is_good(&f.0)) {
        let is_same = |q: &Place| {
            let mut both = p.parts.iter().zip(&q.parts);
            both.all(|(a, b)| (a - b).abs() < APART)
        };
        // Where an unknown is not told, any value of it is as good.
        if untold.is_empty() && !is_same(&best) && !others.iter().any(|q| is_same(q)) {
            others.push(p);
        }
    }
    let is_end = |i: &usize| !(AT_END..=1.0 - AT_END).contains(&best.parts[*i]);
    Ok(Back {
        at: search.values(&best.parts),
        sure,
        missed: (best.sum / count as f64).sqrt(),
        at_end: (0..dims).filter(is_end).collect(),
        others: others.iter().map(|p| search.values(&p.parts)).collect(),
        untold,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMES: [f64; 6] = [0.0, 0.5, 1.0, 2.0, 3.0, 5.0];

    /// `a e^-bt`, measured at [`TIMES`], less that of the true values.
    fn decay(p: &[f64], off: &[f64]) -> Option<Vec<f64>> {
        let course = |a: f64, b: f64, t: f64| a * (-b * t).exp();
        let both = TIMES.iter().zip(off);
        Some(
            both.map(|(t, o)| course(p[0], p[1], *t) - course(4.0, 0.7, *t) - o)
                .collect(),
        )
    }

    #[test]
    fn a_curve_made_from_known_values_gives_them_back() {
        let own = found_back(&[[0.0, 10.0], [0.1, 3.0]], 6, &mut |p| decay(p, &[0.0; 6]));
        let own = own.unwrap();
        assert!((own.at[0] - 4.0).abs() < 1e-6 && (own.at[1] - 0.7).abs() < 1e-6);
        assert!(own.missed < 1e-7 && own.untold.is_empty() && own.at_end.is_empty());
        assert!(own.others.is_empty(), "{:?}", own.others);
        // Values that are off by chance: the answer says by how much.
        let off = [0.02, -0.03, 0.01, 0.02, -0.02, 0.01];
        let own = found_back(&[[0.0, 10.0], [0.1, 3.0]], 6, &mut |p| decay(p, &off)).unwrap();
        let sure: Vec<f64> = own.sure.iter().map(|s| s.unwrap()).collect();
        assert!(sure[0] > 1e-3 && sure[0] < 0.3, "{sure:?}");
        assert!((own.at[0] - 4.0).abs() < 2.0 * sure[0]);
        assert!((own.at[1] - 0.7).abs() < 2.0 * sure[1]);
    }

    /// The spread of a mean of n values is that of one over the root of n.
    #[test]
    fn a_mean_has_the_band_of_the_books() {
        let seen = [1.0, 2.0, 4.0, 5.0];
        let mut misses = |p: &[f64]| Some(seen.iter().map(|s| p[0] - s).collect::<Vec<f64>>());
        let own = found_back(&[[-10.0, 10.0]], 4, &mut misses).unwrap();
        assert!((own.at[0] - 3.0).abs() < 1e-8);
        // Squares 4 + 1 + 1 + 4 over 3, then over 4; 3.18245 of Student.
        let known = 3.182_45 * (10.0f64 / 3.0 / 4.0).sqrt();
        assert!((own.sure[0].unwrap() - known).abs() < 1e-4, "{own:?}");
    }

    /// `60 e^-0.03t + 20` with errors, against a program of its own.
    #[test]
    fn a_measured_curve_gives_its_values_with_bands() {
        let off = [1.0, -1.0, 0.5, 0.0, -0.5, 1.0, 0.0, -1.0, 0.5, -0.5, 0.0];
        let law = |p: &[f64], t: f64| p[0] * (-p[1] * t).exp() + p[2];
        let mut misses = |p: &[f64]| {
            let one = |(n, o): (usize, &f64)| {
                let t = 10.0 * n as f64;
                law(p, t) - law(&[60.0, 0.03, 20.0], t) - 0.5 * o
            };
            Some(off.iter().enumerate().map(one).collect::<Vec<f64>>())
        };
        let ranges = [[1.0, 200.0], [0.001, 0.5], [0.0, 100.0]];
        let own = found_back(&ranges, 11, &mut misses).unwrap();
        let known = [(60.2111, 0.9597), (0.030_192, 0.001_355), (20.0233, 0.8751)];
        for ((at, sure), (v, band)) in own.at.iter().zip(&own.sure).zip(known) {
            assert!((at / v - 1.0).abs() < 1e-4, "{own:?}");
            assert!((sure.unwrap() / band - 1.0).abs() < 1e-3, "{own:?}");
        }
    }

    #[test]
    fn what_cannot_be_told_is_named() {
        // Only the product of the two is seen, and nothing of the third.
        let mut product = |p: &[f64]| Some(vec![p[0] * p[1] - 6.0, 2.0 * p[0] * p[1] - 12.0, 0.0]);
        let ranges = [[1.0, 5.0], [1.0, 5.0], [0.0, 1.0]];
        let own = found_back(&ranges, 3, &mut product).unwrap();
        assert!((own.at[0] * own.at[1] - 6.0).abs() < 1e-6);
        assert_eq!(own.untold, [0, 1, 2]);
        assert!(own.sure.iter().all(Option::is_none));
        // Both roots of x² = 4 are as good.
        let mut both = |p: &[f64]| Some(vec![p[0] * p[0] - 4.0]);
        let own = found_back(&[[-5.0, 5.0]], 1, &mut both).unwrap();
        assert_eq!(own.others.len(), 1, "{own:?}");
        assert!((own.others[0][0] + own.at[0]).abs() < 1e-6);
        // The true value lies beyond the range.
        let mut far = |p: &[f64]| Some(vec![p[0] - 9.0]);
        let own = found_back(&[[0.0, 5.0]], 1, &mut far).unwrap();
        assert_eq!((own.at[0], own.at_end), (5.0, vec![0]));
        let few = found_back(&[[0.0, 5.0], [0.0, 1.0]], 1, &mut far);
        assert_eq!(few, Err(NotFound::TooFew { needed: 2 }));
    }
}
