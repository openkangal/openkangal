// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mean and spread of numbers that come one after the other, without keeping
//! them (Welford 1962), and how two lists of numbers go together: along a
//! line (Pearson 1896) or only in the same order (Spearman 1904).

/// The mean and the spread of the numbers taken in so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moments {
    count: usize,
    mean: f64,
    squares: f64,
}

impl Moments {
    pub fn take(&mut self, v: f64) {
        self.count += 1;
        let off = v - self.mean;
        self.mean += off / self.count as f64;
        self.squares += off * (v - self.mean);
    }

    pub fn of(all: impl IntoIterator<Item = f64>) -> Moments {
        let mut out = Moments::default();
        all.into_iter().for_each(|v| out.take(v));
        out
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn mean(&self) -> f64 {
        self.mean
    }

    /// The root of the mean square about the mean, over one less than there
    /// are; 0 for a single number.
    pub fn spread(&self) -> f64 {
        match self.count {
            0 | 1 => 0.0,
            n => (self.squares / (n - 1) as f64).sqrt(),
        }
    }
}

/// How well `b` follows `a` along a line: 1 or -1 exactly so, 0 not at all.
/// None: one of them does not change.
pub fn along_a_line(a: &[f64], b: &[f64]) -> Option<f64> {
    let count = a.len().min(b.len());
    let (a, b) = (&a[..count], &b[..count]);
    let [x, y] = [a, b].map(|v| Moments::of(v.iter().copied()));
    let whole = (x.squares * y.squares).sqrt();
    let is_flat = |m: &Moments| !(m.squares > 1e-24 * m.mean * m.mean * count as f64);
    if count < 2 || is_flat(&x) || is_flat(&y) {
        return None;
    }
    let both = a.iter().zip(b).map(|(a, b)| (a - x.mean) * (b - y.mean));
    Some((both.sum::<f64>() / whole).clamp(-1.0, 1.0))
}

/// The place of each number in their order, from 1; equal ones share the
/// middle of theirs.
fn ranks(all: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|a, b| all[*a].total_cmp(&all[*b]));
    let mut out = vec![0.0; all.len()];
    let mut first = 0;
    for alike in order.chunk_by(|a, b| all[*a] == all[*b]) {
        let middle = first as f64 + 0.5 * (alike.len() + 1) as f64;
        alike.iter().for_each(|i| out[*i] = middle);
        first += alike.len();
    }
    out
}

/// How well `b` rises, or falls, whenever `a` rises, on any course.
pub fn in_order(a: &[f64], b: &[f64]) -> Option<f64> {
    let count = a.len().min(b.len());
    along_a_line(&ranks(&a[..count]), &ranks(&b[..count]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_and_spread_by_hand() {
        let m = Moments::of([2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]);
        assert!((m.mean() - 5.0).abs() < 1e-12 && m.count() == 8);
        assert!((m.spread() - (32.0f64 / 7.0).sqrt()).abs() < 1e-12);
        // Far from 0 the digits stay.
        let far = Moments::of([1e9 + 1.0, 1e9 + 2.0, 1e9 + 3.0]);
        assert!((far.spread() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn numbers_that_go_together() {
        let x = [1.0, 2.0, 3.0, 4.0, 5.0];
        let line = x.map(|x| 7.0 - 2.0 * x);
        assert!((along_a_line(&x, &line).unwrap() + 1.0).abs() < 1e-12);
        // A bent course that only rises: in order all the same.
        let bent = x.map(|x: f64| x.exp());
        assert!((in_order(&x, &bent).unwrap() - 1.0).abs() < 1e-12);
        assert!(along_a_line(&x, &bent).unwrap() < 0.95);
        assert_eq!(along_a_line(&x, &[3.0; 5]), None);
        assert_eq!(ranks(&[5.0, 1.0, 5.0, 0.0]), [3.5, 2.0, 3.5, 1.0]);
    }
}
