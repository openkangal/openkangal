// SPDX-License-Identifier: AGPL-3.0-or-later
//! A course over time learned from some courses (Tu and others 2014; McQuarrie,
//! Huang and Willcox 2021): the state one step later from the state and the
//! input held in the step, without the equations behind it.

use crate::dense::{dot, least};
use crate::largest;

/// A run may not pass this many times the largest taught state when it takes
/// its inputs a second time. What is linear and comes to rest by itself adds
/// there what is left of its first run: from rest up to twice as much, as a
/// slow body that has only begun to warm up.
const RUNS_AWAY: f64 = 2.1;

/// One taught course: the states at even steps, one more than there are
/// inputs, each input held through its step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub states: Vec<Vec<f64>>,
    pub inputs: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Learned {
    /// For each state its weights: of the states, the inputs, a constant and
    /// with squares the products of two states.
    weights: Vec<Vec<f64>>,
    has_squares: bool,
    /// The largest miss of the taught runs, each run anew from its start, as a
    /// part of the largest state.
    pub error: f64,
}

fn row(x: &[f64], u: &[f64], has_squares: bool) -> Vec<f64> {
    let mut out: Vec<f64> = x.iter().chain(u).copied().collect();
    out.push(1.0);
    if has_squares {
        for (i, a) in x.iter().enumerate() {
            out.extend(x[i..].iter().map(|b| a * b));
        }
    }
    out
}

impl Learned {
    /// From `runs` with the same states and inputs. Weights are held small by
    /// so much that the model does not run away over twice the taught time and
    /// misses least. None: nothing holds, or the runs are too short.
    pub fn teach(runs: &[Run], has_squares: bool) -> Option<Learned> {
        let mut rows = Vec::new();
        let mut next = Vec::new();
        for r in runs {
            if r.inputs.is_empty() || r.states.len() != r.inputs.len() + 1 {
                return None;
            }
            for (k, u) in r.inputs.iter().enumerate() {
                rows.push(row(&r.states[k], u, has_squares));
                next.push(r.states[k + 1].clone());
            }
        }
        let (columns, states) = (rows.first()?.len(), next.first()?.len());
        let linear = states + runs[0].inputs[0].len() + 1;
        let size = |c: usize| rows.iter().map(|r| r[c] * r[c]).sum::<f64>().sqrt();
        let largest_column = largest((0..columns).map(size));
        let held = |by: [f64; 2]| {
            let (mut rows, mut next) = (rows.clone(), next.clone());
            for c in 0..columns {
                let mut own = vec![0.0; columns];
                own[c] = by[usize::from(c >= linear)] * largest_column;
                rows.push(own);
                next.push(vec![0.0; states]);
            }
            let found = least(&rows, &next)?;
            let of = |s: usize| found.iter().map(|w| w[s]).collect();
            let mut own = Learned {
                weights: (0..states).map(of).collect(),
                has_squares,
                error: 0.0,
            };
            own.error = own.miss(runs)?;
            Some(own)
        };
        let tens = || (0..=10).map(|e| 10f64.powi(e - 8));
        let own: Vec<[f64; 2]> = match has_squares {
            true => tens().flat_map(|a| tens().map(move |b| [a, b])).collect(),
            false => tens().map(|a| [a, a]).collect(),
        };
        // Without any weight too: what is linear comes back exactly.
        let all = std::iter::once([0.0; 2]).chain(own);
        all.filter_map(held)
            .min_by(|a, b| a.error.total_cmp(&b.error))
    }

    pub fn step(&self, x: &[f64], u: &[f64]) -> Vec<f64> {
        let own = row(x, u, self.has_squares);
        self.weights.iter().map(|w| dot(w, &own)).collect()
    }

    /// The states from `start` under `inputs`, one held in each step.
    pub fn run(&self, start: &[f64], inputs: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let mut out = vec![start.to_vec()];
        for u in inputs {
            let next = self.step(&out[out.len() - 1], u);
            out.push(next);
        }
        out
    }

    /// None: it runs away when a run takes its inputs twice, one time after the other.
    fn miss(&self, runs: &[Run]) -> Option<f64> {
        let whole = largest(runs.iter().flat_map(|r| r.states.iter().flatten().copied()));
        let mut worst = 0.0;
        for r in runs {
            let inputs = [&r.inputs[..], &r.inputs[..]].concat();
            let own = self.run(&r.states[0], &inputs);
            let highest = largest(own.iter().flatten().copied());
            // Also when it is no number.
            if !(highest <= RUNS_AWAY * whole) {
                return None;
            }
            let both = own.iter().flatten().zip(r.states.iter().flatten());
            worst = f64::max(worst, largest(both.map(|(a, b)| a - b)));
        }
        Some(worst / whole.max(f64::MIN_POSITIVE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One step of 0.1 s of `x' = [-0.5 0.2; 0.1 -1] x + [1; 0.5] u`, by the
    /// series of the exponential of the whole matrix.
    fn known_step() -> [[f64; 3]; 2] {
        let a = [[-0.05, 0.02, 0.1], [0.01, -0.1, 0.05], [0.0; 3]];
        let mut term = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut sum = term;
        for i in 1..20 {
            let mut next = [[0.0; 3]; 3];
            for r in 0..3 {
                for c in 0..3 {
                    let own: f64 = (0..3).map(|k| term[r][k] * a[k][c]).sum();
                    next[r][c] = own / f64::from(i);
                    sum[r][c] += next[r][c];
                }
            }
            term = next;
        }
        [sum[0], sum[1]]
    }

    fn input(i: u32) -> f64 {
        let i = f64::from(i);
        (0.13 * i).sin() + 0.3 * (0.041 * i).sin().signum()
    }

    #[test]
    fn a_linear_system_comes_back() {
        let known = known_step();
        let mut run = Run {
            states: vec![vec![0.0, 0.0]],
            inputs: (0..200).map(|i| vec![input(i)]).collect(),
        };
        for u in run.inputs.clone() {
            let x = run.states[run.states.len() - 1].clone();
            let next = known.map(|w| w[0] * x[0] + w[1] * x[1] + w[2] * u[0]);
            run.states.push(next.to_vec());
        }
        let own = Learned::teach(&[run], false).unwrap();
        assert!(own.error < 1e-10, "{}", own.error);
        for (found, known) in own.weights.iter().zip(known) {
            assert!(found.iter().zip(known).all(|(a, b)| (a - b).abs() < 1e-9));
            assert!(found[3].abs() < 1e-9);
        }
    }

    /// `x' = (1 - x) / 50` for ten steps: it has only begun to rise, goes to
    /// 1.82 times as high in the next ten and to 5.5 times in the end.
    #[test]
    fn a_slow_rise_is_not_taken_for_running_away() {
        let after = |x: f64| x + 0.02 * (1.0 - x);
        let mut run = Run {
            states: vec![vec![0.0]],
            inputs: vec![vec![1.0]; 10],
        };
        for k in 0..10 {
            run.states.push(vec![after(run.states[k][0])]);
        }
        let twice = [&run.inputs[..], &run.inputs[..]].concat();
        let own = Learned::teach(&[run], false).unwrap();
        assert!(own.error < 1e-3, "{}", own.error);
        let far = own.run(&[0.0], &twice);
        assert!((far[20][0] / (1.0 - 0.98f64.powi(20)) - 1.0).abs() < 0.01);
    }

    /// `x' = u - x²`, small steps: the squares are found.
    #[test]
    fn a_square_is_learned_with_squares() {
        let after = |x: f64, u: f64| x + 0.05 * (u - x * x);
        let run = |from: f64, u: f64| {
            let inputs = vec![vec![u]; 80];
            let mut states = vec![vec![from]];
            for k in 0..80 {
                states.push(vec![after(states[k][0], u)]);
            }
            Run { states, inputs }
        };
        let runs = [run(0.0, 1.0), run(0.0, 2.0), run(1.5, 0.5)];
        let own = Learned::teach(&runs, true).unwrap();
        assert!(own.error < 1e-6, "{}", own.error);
        let other = run(0.3, 1.4);
        let found = own.run(&other.states[0], &other.inputs);
        assert!((found[80][0] - other.states[80][0]).abs() < 1e-5);
        assert!(Learned::teach(&runs, false).is_none_or(|l| l.error > 1e-3));
    }
}
