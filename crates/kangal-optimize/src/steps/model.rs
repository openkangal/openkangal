// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is expected of a goal or a limit around a point, from its slopes
//! there, and the best place by that within a box.
//!
//! A value that falls with a dimension is taken to go with the reciprocal of
//! it, one that rises with it straight: both are convex, and sizes of parts
//! behave much like that (C. Fleury, "CONLIN: an efficient dual optimizer based
//! on convex approximation concepts", Structural Optimization 1, 1989). A
//! curvature on top makes it agree with points told since, which makes the
//! steps end where they should (K. Svanberg, "A class of globally convergent
//! optimization methods based on conservative convex separable approximations",
//! SIAM J. Optim. 12, 2002). Each dimension stands alone in it, so the best
//! place follows from one multiplier for each limit.

/// What a value does with one dimension `x`: `a x + b / (x - zero) + c/2 (x - at)²`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Along {
    a: f64,
    b: f64,
    c: f64,
}

/// The point everything is seen from, in parts of the ranges.
#[derive(Clone, Copy, Debug)]
pub(super) struct Around<'a> {
    pub(super) at: &'a [f64],
    /// Where each dimension itself is 0; none: that is not below its range.
    pub(super) zero: &'a [Option<f64>],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Model {
    value: f64,
    along: Vec<Along>,
}

/// A point told before or after, with its slopes when it has some.
pub(super) struct Seen<'a> {
    pub(super) at: &'a [f64],
    pub(super) value: f64,
    pub(super) slopes: Option<&'a [f64]>,
}

/// Dimensions that moved by less than this part of the one that moved most say
/// nothing of a curvature.
const MOVED: f64 = 0.1;

impl Model {
    /// With this value and these slopes at the point.
    pub(super) fn new(around: Around, value: f64, slopes: &[f64]) -> Model {
        let own = slopes.iter().zip(around.at).zip(around.zero);
        let along = own.map(|((s, at), zero)| match zero {
            Some(zero) if *s < 0.0 && at > zero => Along {
                b: -s * (at - zero).powi(2),
                ..Along::default()
            },
            _ => Along {
                a: *s,
                ..Along::default()
            },
        });
        Model {
            value,
            along: along.collect(),
        }
    }

    /// How fast it changes with dimension `i` at `x`.
    fn slope(&self, around: Around, i: usize, x: f64) -> f64 {
        let own = self.along[i];
        let bent = match around.zero[i] {
            Some(zero) if own.b > 0.0 => own.b / (x - zero).powi(2),
            _ => 0.0,
        };
        own.a - bent + own.c * (x - around.at[i])
    }

    pub(super) fn at(&self, around: Around, p: &[f64]) -> f64 {
        let each = self.along.iter().enumerate().map(|(i, own)| {
            let way = p[i] - around.at[i];
            let bent = match around.zero[i] {
                Some(zero) if own.b > 0.0 => own.b / (p[i] - zero) - own.b / (around.at[i] - zero),
                _ => 0.0,
            };
            own.a * way + bent + 0.5 * own.c * way * way
        });
        self.value + each.sum::<f64>()
    }

    /// Bends it by how the slopes at `seen` differ from those told there.
    pub(super) fn bend(&mut self, around: Around, seen: &Seen) {
        let Some(slopes) = seen.slopes else {
            return;
        };
        let way = |i: usize| seen.at[i] - around.at[i];
        let most = (0..self.along.len()).fold(0.0f64, |m, i| m.max(way(i).abs()));
        for (i, there) in slopes.iter().enumerate() {
            let by = way(i);
            if by.abs() > MOVED * most && by != 0.0 {
                let off = there - self.slope(around, i, seen.at[i]);
                self.along[i].c += (off / by).max(0.0);
            }
        }
    }

    /// Bends it in all directions until it is not below the value of `seen`.
    pub(super) fn raise(&mut self, around: Around, seen: &Seen) {
        let far: f64 = (seen.at.iter().zip(around.at))
            .map(|(a, b)| (a - b).powi(2))
            .sum();
        let short = seen.value - self.at(around, seen.at);
        if far > 0.0 && short > 0.0 {
            let more = 2.0 * short / far;
            self.along.iter_mut().for_each(|own| own.c += more);
        }
    }

    fn steepest(&self, around: Around) -> f64 {
        let all = (0..self.along.len()).map(|i| self.slope(around, i, around.at[i]).abs());
        all.fold(0.0, f64::max)
    }
}

/// Rounds over the multipliers, halvings of each and of each dimension.
const ROUNDS: usize = 120;
const HALVINGS: usize = 60;
/// A multiplier is at most so many times what weighs a limit like the goal:
/// where the limits cannot all be kept, passing them least counts.
const HEAVIEST: f64 = 1e5;
/// The curvature that makes the best place a single one, as a part of what
/// would turn the goal round within the box.
const LITTLE: f64 = 1e-2;

/// The place between `low` and `high` where `goal` is least with every one of
/// `limits` at most 0.
pub(super) fn best(
    around: Around,
    goal: &Model,
    limits: &[Model],
    low: &[f64],
    high: &[f64],
) -> Vec<f64> {
    let count = around.at.len();
    let steep = goal.steepest(around).max(f64::MIN_POSITIVE);
    let wide = (0..count).fold(0.0f64, |m, i| m.max(high[i] - low[i]));
    let own = LITTLE * steep / wide.max(f64::MIN_POSITIVE);
    let most: Vec<f64> = (limits.iter())
        .map(|l| HEAVIEST * steep / l.steepest(around).max(f64::MIN_POSITIVE))
        .collect();
    let place = |weights: &[f64]| -> Vec<f64> {
        let one = |i: usize| {
            let slope = |x: f64| {
                let limited = limits.iter().zip(weights).filter(|(_, w)| **w > 0.0);
                let limited: f64 = limited.map(|(l, w)| w * l.slope(around, i, x)).sum();
                goal.slope(around, i, x) + own * (x - around.at[i]) + limited
            };
            // The slope only rises.
            halve(low[i], high[i], |x| slope(x) > 0.0)
        };
        (0..count).map(one).collect()
    };
    let mut weights = vec![0.0; limits.len()];
    for _ in 0..ROUNDS {
        let mut moved = 0.0f64;
        for (n, limit) in limits.iter().enumerate() {
            let kept = |w: f64| {
                let mut all = weights.clone();
                all[n] = w;
                limit.at(around, &place(&all)) <= 0.0
            };
            let next = match kept(0.0) {
                true => 0.0,
                false => halve(0.0, most[n], kept),
            };
            let step = (next - weights[n]).abs() / most[n];
            // What is no number has not settled.
            if step > moved || step.is_nan() {
                moved = step;
            }
            weights[n] = next;
        }
        if moved * HEAVIEST < 1e-6 {
            break;
        }
    }
    place(&weights)
}

/// The least of `low` to `high` from where on `is` holds; `high` when nowhere.
fn halve(mut low: f64, mut high: f64, is: impl Fn(f64) -> bool) -> f64 {
    if is(low) {
        return low;
    }
    for _ in 0..HALVINGS {
        let middle = 0.5 * (low + high);
        match is(middle) {
            true => high = middle,
            false => low = middle,
        }
    }
    high
}

#[cfg(test)]
mod tests {
    use super::*;

    const AROUND: Around = Around {
        at: &[0.5, 0.5],
        zero: &[Some(0.0), Some(0.0)],
    };

    /// The least `x + y` with `1 / x + 1 / y` at most 5: both 0.4.
    #[test]
    fn a_sum_of_reciprocals_is_exact() {
        let goal = Model::new(AROUND, 1.0, &[1.0, 1.0]);
        let limit = Model::new(AROUND, -1.0, &[-4.0, -4.0]);
        let found = best(AROUND, &goal, &[limit], &[0.1; 2], &[1.0; 2]);
        assert!(found.iter().all(|v| (v - 0.4).abs() < 1e-6), "{found:?}");
    }

    #[test]
    fn two_limits_hold_at_once_and_none_is_passed_more_than_it_must() {
        let goal = Model::new(AROUND, 1.0, &[1.0, 1.0]);
        // x at least 0.6, y at least 0.7.
        let limits = [[-1.0, 0.0], [0.0, -1.0]].map(|s| {
            let around = Around {
                zero: &[None, None],
                ..AROUND
            };
            let by = if s[0] == 0.0 { 0.2 } else { 0.1 };
            Model::new(around, by, &s)
        });
        let own = best(AROUND, &goal, &limits, &[0.0; 2], &[1.0; 2]);
        assert!((own[0] - 0.6).abs() < 1e-6 && (own[1] - 0.7).abs() < 1e-6);
        // Out of reach: as near as it goes.
        let own = best(AROUND, &goal, &limits, &[0.45; 2], &[0.55; 2]);
        assert_eq!(own, [0.55; 2]);
    }

    #[test]
    fn a_model_agrees_with_what_was_seen_since() {
        let mut own = Model::new(AROUND, 1.0, &[1.0, -1.0]);
        let seen = Seen {
            at: &[0.6, 0.6],
            value: 3.0,
            slopes: Some(&[2.0, -1.0]),
        };
        own.bend(AROUND, &seen);
        assert!((own.slope(AROUND, 0, 0.6) - 2.0).abs() < 1e-12);
        own.raise(AROUND, &seen);
        assert!((own.at(AROUND, seen.at) - 3.0).abs() < 1e-12);
        assert_eq!(own.at(AROUND, AROUND.at), 1.0);
    }
}
