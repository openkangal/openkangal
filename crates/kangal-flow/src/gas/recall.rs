// SPDX-License-Identifier: AGPL-3.0-or-later
//! Learns from the last rounds of a steady flow: of all mixtures of them it takes the
//! one that would have changed least (D. G. Anderson, "Iterative procedures for
//! nonlinear integral equations", J. ACM 12, 1965). Waves that run to and fro
//! between openings and walls die out in tens of rounds instead of thousands.

use super::point::Five;
use crate::parallel;
use std::collections::VecDeque;

/// Rounds that are remembered.
const DEEP: usize = 8;
/// Keeps rounds that are nearly alike from getting huge parts.
const FIRM: f64 = 1e-10;

/// What the changes of mass, momentum and energy are measured by.
#[derive(Clone, Copy)]
pub(super) struct Scale {
    /// kg/m³
    pub density: f64,
    /// m/s
    pub sound: f64,
}

impl Scale {
    fn dot(&self, a: &Five, b: &Five) -> f64 {
        let (p, e) = (self.sound, self.sound * self.sound);
        (a.mass * b.mass + a.momentum.dot(b.momentum) / (p * p) + a.energy * b.energy / (e * e))
            / (self.density * self.density)
    }
}

/// How the state and its change differ from one round to the next.
struct Pair {
    state: Vec<Five>,
    change: Vec<Five>,
}

#[derive(Default)]
pub(super) struct Recall {
    pairs: VecDeque<Pair>,
    last: Option<Pair>,
}

impl Recall {
    pub fn forget(&mut self) {
        self.pairs.clear();
        self.last = None;
    }

    /// The change to take in place of `change`, which the round found for `state`.
    pub fn better(
        &mut self,
        scale: Scale,
        volume: &[f64],
        state: &[Five],
        change: Vec<Five>,
    ) -> Vec<Five> {
        let n = state.len();
        if let Some(old) = self.last.take() {
            self.pairs.push_back(Pair {
                state: parallel::collect(n, 10, |i| state[i] - old.state[i]),
                change: parallel::collect(n, 10, |i| change[i] - old.change[i]),
            });
            if self.pairs.len() > DEEP {
                self.pairs.pop_front();
            }
        }
        let parts = self.parts(scale, volume, &change);
        let out = parallel::collect(n, 20 * parts.len().max(1), |i| {
            let mut sum = change[i];
            for (p, part) in self.pairs.iter().zip(&parts) {
                sum += (p.state[i] + p.change[i]) * -part;
            }
            sum
        });
        self.last = Some(Pair {
            state: state.to_vec(),
            change,
        });
        out
    }

    /// The parts of the remembered differences that leave the least change.
    fn parts(&self, scale: Scale, volume: &[f64], change: &[Five]) -> Vec<f64> {
        let k = self.pairs.len();
        let dot = |a: &[Five], b: &[Five]| {
            parallel::sum(a.len(), 15, |i| scale.dot(&a[i], &b[i]) * volume[i])
        };
        let mut m = vec![vec![0.0; k + 1]; k];
        for i in 0..k {
            for j in 0..=i {
                let d = dot(&self.pairs[i].change, &self.pairs[j].change);
                (m[i][j], m[j][i]) = (d, d);
            }
            m[i][k] = dot(&self.pairs[i].change, change);
        }
        solved(m)
    }
}

/// Solves the symmetric system `m`, its right side last in each row. All zeros when
/// it cannot be solved.
fn solved(mut m: Vec<Vec<f64>>) -> Vec<f64> {
    let k = m.len();
    // To unit diagonals, so that old, large changes do not hide the newest.
    let size: Vec<f64> = (0..k).map(|i| m[i][i].sqrt()).collect();
    if size.iter().any(|s| !s.is_finite() || *s <= 0.0) {
        return vec![0.0; k];
    }
    for i in 0..k {
        for j in 0..k {
            m[i][j] /= size[i] * size[j];
        }
        m[i][k] /= size[i];
        m[i][i] += FIRM;
    }
    for i in 0..k {
        let row = m[i].clone();
        for below in m.iter_mut().skip(i + 1) {
            let f = below[i] / row[i];
            for (to, from) in below.iter_mut().zip(&row).skip(i) {
                *to -= f * from;
            }
        }
    }
    let mut out = vec![0.0; k];
    for i in (0..k).rev() {
        let known: f64 = (i + 1..k).map(|j| m[i][j] * out[j]).sum();
        out[i] = (m[i][k] - known) / m[i][i];
    }
    if out.iter().any(|v| !v.is_finite()) {
        return vec![0.0; k];
    }
    out.iter().zip(&size).map(|(v, s)| v / s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    /// Rounds that each take away a part of what is off, slow ones too.
    #[test]
    fn slow_rounds_become_fast() {
        let slow = [0.001, 0.01, 0.05, 0.3, 0.9, 1.5];
        let mut state = vec![Five::default(); slow.len()];
        let goal = |i: usize| Five {
            mass: 1.0 + i as f64,
            momentum: DVec3::new(0.0, i as f64, 1.0),
            energy: 2.0,
        };
        let scale = Scale {
            density: 1.0,
            sound: 1.0,
        };
        let mut recall = Recall::default();
        for _ in 0..25 {
            let change = (state.iter().zip(&slow).enumerate())
                .map(|(i, (s, part))| (goal(i) - *s) * *part)
                .collect();
            let better = recall.better(scale, &[1.0; 6], &state, change);
            for (s, c) in state.iter_mut().zip(better) {
                *s += c;
            }
        }
        for (i, s) in state.iter().enumerate() {
            let off = goal(i) - *s;
            assert!(scale.dot(&off, &off) < 1e-12, "{i}: {off:?}");
        }
    }
}
