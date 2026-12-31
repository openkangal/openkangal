// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motion that suits a structure and the flow around it alike, found from tries.
//!
//! A try gives the structure a motion `x`; the flow with it pushes the structure, which
//! then wants to move as `y(x)`. Sought is `y(x) = x`. Taking `y` as the next `x` grows
//! without end when the fluid is heavy beside the structure. Instead what the tries so far
//! have shown is used: by how much `y - x` changed with each change of `x`. The next motion
//! is the one for which, by them, nothing is left (interface quasi-Newton with least
//! squares: J. Degroote, K.-J. Bathe, J. Vierendeels, Computers & Structures 87 (2009) 793).
//! What was learnt in earlier steps in time is kept for a few of them.

/// Columns of earlier steps are used for so many steps.
const STEPS_KEPT: usize = 4;
/// Columns at most: more say little that is new.
const MOST: usize = 40;
/// A change that others explain but for this part of it says nothing new.
const NEW: f64 = 1e-4;

/// One change between two tries.
struct Learnt {
    /// Of what was left, `y - x`.
    left: Vec<f64>,
    /// Of `y`.
    wants: Vec<f64>,
    step: usize,
}

pub struct Agreement {
    /// The part of `y - x` that is taken while nothing is known.
    first: f64,
    learnt: Vec<Learnt>,
    last: Option<(Vec<f64>, Vec<f64>)>,
    step: usize,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn less(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a - b).collect()
}

impl Agreement {
    pub fn new(first: f64) -> Agreement {
        Agreement {
            first,
            learnt: Vec::new(),
            last: None,
            step: 0,
        }
    }

    /// The motion to try after `x`, which the structure answered with `wants`.
    pub fn next(&mut self, x: &[f64], wants: &[f64]) -> Vec<f64> {
        let left = less(wants, x);
        if let Some((left_before, wants_before)) = self.last.take() {
            self.learnt.insert(
                0,
                Learnt {
                    left: less(&left, &left_before),
                    wants: less(wants, &wants_before),
                    step: self.step,
                },
            );
            self.learnt.truncate(MOST);
        }
        self.last = Some((left.clone(), wants.to_vec()));
        if self.learnt.is_empty() {
            return x
                .iter()
                .zip(&left)
                .map(|(x, l)| x + self.first * l)
                .collect();
        }
        // The changes made square to each other, the newest first, each with what it does
        // to `y`; then what is left is taken off along them.
        let mut square: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
        self.learnt.retain(|l| {
            let size = dot(&l.left, &l.left).sqrt();
            let (mut v, mut w) = (l.left.clone(), l.wants.clone());
            for _ in 0..2 {
                for (q, moves) in &square {
                    let part = dot(q, &v);
                    v.iter_mut().zip(q).for_each(|(v, q)| *v -= part * q);
                    w.iter_mut().zip(moves).for_each(|(w, m)| *w -= part * m);
                }
            }
            let own = dot(&v, &v).sqrt();
            let new = own > NEW * size && own > 0.0 && own.is_finite();
            if new {
                v.iter_mut().for_each(|v| *v /= own);
                w.iter_mut().for_each(|w| *w /= own);
                square.push((v, w));
            }
            new
        });
        let mut out = wants.to_vec();
        for (q, moves) in &square {
            let part = dot(q, &left);
            out.iter_mut().zip(moves).for_each(|(o, m)| *o -= part * m);
        }
        out
    }

    /// The step in time is done: the next tries start from another flow.
    pub fn end_step(&mut self) {
        self.last = None;
        self.step += 1;
        let oldest = self.step.saturating_sub(STEPS_KEPT);
        self.learnt.retain(|l| l.step >= oldest);
    }
}

#[cfg(test)]
mod tests {
    use super::Agreement;

    /// A linear answer that pushes back five times as hard as it is pushed: taken as it is
    /// each round would be five times worse than the last.
    #[test]
    fn an_answer_that_overshoots_is_brought_to_rest() {
        let wants = |x: &[f64]| -> Vec<f64> {
            let n = x.len();
            (0..n)
                .map(|i| {
                    let beside = 0.3 * x[(i + 1) % n];
                    1.0 + i as f64 - (5.0 + 0.2 * (i % 3) as f64) * x[i] + beside
                })
                .collect()
        };
        let mut agree = Agreement::new(0.2);
        let mut x = vec![0.0; 30];
        let mut off = f64::INFINITY;
        let mut rounds = 0;
        while off > 1e-9 && rounds < 40 {
            let y = wants(&x);
            off = y
                .iter()
                .zip(&x)
                .map(|(y, x)| (y - x).abs())
                .fold(0.0, kangal_field::larger);
            x = agree.next(&x, &y);
            rounds += 1;
        }
        println!("{rounds} rounds, {off}");
        assert!(off <= 1e-9, "{off}");
        // Another load: what was learnt serves again.
        agree.end_step();
        let wants = |x: &[f64]| -> Vec<f64> { wants(x).iter().map(|v| v + 0.5).collect() };
        let first = rounds;
        (off, rounds) = (f64::INFINITY, 0);
        while off > 1e-9 && rounds < 40 {
            let y = wants(&x);
            off = y
                .iter()
                .zip(&x)
                .map(|(y, x)| (y - x).abs())
                .fold(0.0, kangal_field::larger);
            x = agree.next(&x, &y);
            rounds += 1;
        }
        println!("{rounds} rounds, {off}");
        assert!(off <= 1e-9 && rounds < first, "{rounds} of {first}, {off}");
    }
}
