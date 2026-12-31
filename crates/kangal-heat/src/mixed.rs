// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds that learn from those before (D. G. Anderson 1965): of all states so far
//! the one is taken for which the change would have been the smallest if changes
//! followed the states in proportion. That holds near the end, so what one round
//! alone would only halve, or make larger, still settles.

/// Rounds looked back at.
const DEEP: usize = 8;
/// A change that is this much a mix of the later ones says nothing new.
const NEW: f64 = 1e-6;

#[derive(Default)]
pub(crate) struct Mixed {
    /// The state and the change of the last round.
    last: Option<(Vec<f64>, Vec<f64>)>,
    /// How states and changes differed from round to round, the newest last.
    steps: Vec<(Vec<f64>, Vec<f64>)>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn less(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a - b).collect()
}

impl Mixed {
    /// What to change `state` by, when a round alone would by `change`.
    pub fn next(&mut self, state: &[f64], change: Vec<f64>) -> Vec<f64> {
        if let Some((s, c)) = &self.last {
            self.steps.push((less(state, s), less(&change, c)));
            if self.steps.len() > DEEP {
                self.steps.remove(0);
            }
        }
        self.last = Some((state.to_vec(), change.clone()));
        // The least squares by directions that stand on each other. With each
        // goes what it does to the next state.
        let mut out = change.clone();
        let mut left = change;
        let mut known: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
        for (ds, dc) in self.steps.iter().rev() {
            let (mut way, mut both) = (dc.clone(), Vec::with_capacity(ds.len()));
            both.extend(ds.iter().zip(dc).map(|(s, c)| s + c));
            let whole = dot(&way, &way);
            for (w, b) in &known {
                let part = dot(w, &way);
                way.iter_mut().zip(w).for_each(|(x, w)| *x -= part * w);
                both.iter_mut().zip(b).for_each(|(x, b)| *x -= part * b);
            }
            let size = dot(&way, &way);
            // Also for no number.
            if !(size > NEW * NEW * whole) {
                continue;
            }
            let size = size.sqrt();
            way.iter_mut().for_each(|x| *x /= size);
            both.iter_mut().for_each(|x| *x /= size);
            let part = dot(&way, &left);
            left.iter_mut().zip(&way).for_each(|(x, w)| *x -= part * w);
            out.iter_mut().zip(&both).for_each(|(x, b)| *x -= part * b);
            known.push((way, both));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `x = a x + b` with parts that would shrink slowly, swing and grow.
    #[test]
    fn rounds_that_alone_go_astray_settle() {
        let a = [0.9, -0.8, 1.7, 0.2];
        let mut x = vec![0.0; 4];
        let mut mixed = Mixed::default();
        for _ in 0..7 {
            let change = (0..4).map(|i| a[i] * x[i] + 1.0 - x[i]).collect();
            let next = mixed.next(&x, change);
            x.iter_mut().zip(next).for_each(|(x, d)| *x += d);
        }
        for (x, a) in x.iter().zip(a) {
            assert!((x - 1.0 / (1.0 - a)).abs() < 1e-7, "{x} for {a}");
        }
    }
}
