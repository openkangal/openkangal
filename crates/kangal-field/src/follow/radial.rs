// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moves given at points and carried smoothly to all others, by functions of the
//! distance to the points and a linear part: A. de Boer, "Computational fluid-structure
//! interaction", thesis, Delft 2008, chapter 4. The function is the one of Wendland that
//! is twice smooth. Of many points only those that count are taken, the ones with the
//! largest rest first.

use super::FollowFault;
use crate::vec3::{add, cross, dot, norm, sub, V3};

/// Up to so many points each has a function.
const ALL: usize = 2000;
/// With more than so many functions the table of them is too large.
const MOST: usize = 5000;
/// A point has a function of its own when at least this of it is not told by the others.
const APART: f64 = 1e-13;
/// Points nearer to a line or a plane than this part of their size lie in it.
const FLAT: f64 = 1e-6;

/// Moves of all points of space.
#[derive(Clone, Debug)]
pub struct Radial {
    support: f64,
    centres: Vec<V3>,
    weights: Vec<V3>,
    linear: Linear,
}

/// The function at the distance `r`, over the support.
fn function(r: f64) -> f64 {
    if r >= 1.0 {
        return 0.0;
    }
    let left = 1.0 - r;
    let square = left * left;
    square * square * (4.0 * r + 1.0)
}

/// The directions some points span, seen from their middle: what lies across a plane they
/// are in, or a line, has no term.
#[derive(Clone, Debug)]
struct Span {
    middle: V3,
    size: f64,
    axes: Vec<V3>,
    /// Points that span them, one more than there are directions.
    corners: Vec<usize>,
}

impl Span {
    fn of(at: &[V3]) -> Span {
        let mut middle = [0.0; 3];
        for p in at {
            add(&mut middle, 1.0 / at.len() as f64, *p);
        }
        let farthest = |measure: &dyn Fn(V3) -> f64| {
            let all = at.iter().enumerate().map(|(i, p)| (i, measure(*p)));
            all.fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m })
        };
        let (first, _) = farthest(&|p| norm(sub(p, middle)));
        let from = at[first];
        let (_, size) = farthest(&|p| norm(sub(p, from)));
        let mut out = Span {
            middle,
            size: if size > 0.0 { size } else { 1.0 },
            axes: Vec::new(),
            corners: vec![first],
        };
        while out.axes.len() < 3 {
            let across = |p: V3| {
                out.axes.iter().fold(sub(p, from), |mut left, a| {
                    let along = dot(left, *a);
                    add(&mut left, -along, *a);
                    left
                })
            };
            let (next, far) = farthest(&|p| norm(across(p)));
            if far <= FLAT * out.size {
                break;
            }
            let axis = match out.axes[..] {
                // Square to both to the last digit.
                [a, b] => cross(a, b),
                _ => across(at[next]).map(|x| x / far),
            };
            out.axes.push(axis);
            out.corners.push(next);
        }
        out
    }

    /// How many terms there are.
    fn count(&self) -> usize {
        1 + self.axes.len()
    }

    /// 1 and the coordinates along the axes; the others are 0.
    fn terms(&self, p: V3) -> [f64; 4] {
        let from = sub(p, self.middle);
        let mut out = [1.0, 0.0, 0.0, 0.0];
        for (t, a) in out[1..].iter_mut().zip(&self.axes) {
            *t = dot(from, *a) / self.size;
        }
        out
    }
}

/// A linear change of place.
#[derive(Clone, Debug)]
struct Linear {
    span: Span,
    by_term: [V3; 4],
}

impl Linear {
    /// The one nearest to `moves`.
    fn nearest(span: Span, at: &[V3], moves: &[V3]) -> Linear {
        let mut table = [[0.0; 7]; 4];
        for (p, d) in at.iter().zip(moves) {
            let t = span.terms(*p);
            for (row, a) in table.iter_mut().zip(t) {
                for (x, b) in row.iter_mut().zip(t.iter().chain(d)) {
                    *x += a * b;
                }
            }
        }
        let by_term = solved(table, span.count());
        Linear { span, by_term }
    }

    fn at(&self, p: V3) -> V3 {
        let mut out = [0.0; 3];
        for (t, by) in self.span.terms(p).iter().zip(&self.by_term) {
            add(&mut out, *t, *by);
        }
        out
    }
}

/// The solution of the first `count` rows, each with its three right sides at the end.
fn solved(mut table: [[f64; 7]; 4], count: usize) -> [V3; 4] {
    for k in 0..count {
        let rows = (k..count).max_by(|a, b| table[*a][k].abs().total_cmp(&table[*b][k].abs()));
        table.swap(k, rows.unwrap_or(k));
        let own = table[k];
        for (i, row) in table.iter_mut().enumerate().take(count) {
            if i != k {
                let part = row[k] / own[k];
                for (x, o) in row.iter_mut().zip(own) {
                    *x -= part * o;
                }
            }
        }
    }
    let mut out = [[0.0; 3]; 4];
    for (k, own) in out.iter_mut().enumerate().take(count) {
        *own = std::array::from_fn(|d| table[k][4 + d] / table[k][k]);
    }
    out
}

/// The table of the functions at the points, as the triangle whose square it is.
struct Factor {
    support: f64,
    centres: Vec<V3>,
    rows: Vec<Vec<f64>>,
}

impl Factor {
    /// Takes `p` in; false when the others tell it already.
    fn take(&mut self, p: V3) -> bool {
        let mut row: Vec<f64> = Vec::with_capacity(self.centres.len() + 1);
        for (c, own) in self.centres.iter().zip(&self.rows) {
            let k = row.len();
            let told: f64 = own[..k].iter().zip(&row).map(|(a, b)| a * b).sum();
            let value = function(norm(sub(p, *c)) / self.support);
            row.push((value - told) / own[k]);
        }
        let left = 1.0 - row.iter().map(|x| x * x).sum::<f64>();
        if !(left > APART) {
            return false;
        }
        row.push(left.sqrt());
        self.rows.push(row);
        self.centres.push(p);
        true
    }

    /// Solves for the right side `b`.
    fn solve(&self, b: &mut [f64]) {
        for i in 0..b.len() {
            let row = &self.rows[i];
            let told: f64 = row[..i].iter().zip(&b[..i]).map(|(a, x)| a * x).sum();
            b[i] = (b[i] - told) / row[i];
        }
        for i in (0..b.len()).rev() {
            let row = &self.rows[i];
            let own = b[i] / row[i];
            b[i] = own;
            for (x, a) in b[..i].iter_mut().zip(row) {
                *x -= a * own;
            }
        }
    }
}

impl Radial {
    /// Through `moves` at the points `at`. Of many points as many get a function as are
    /// needed to meet all moves within `near`; of up to 2000 each has one. A point that
    /// stands twice counts once.
    pub fn through(
        at: &[V3],
        moves: &[V3],
        support: f64,
        near: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Radial, FollowFault> {
        let all = if at.len() <= ALL { at.len() } else { 0 };
        Radial::from_the_first(at, moves, support, near, all, stopped)
    }

    /// The same, with functions at the first `begin` points from the start; at least at
    /// those that span the others.
    pub(super) fn from_the_first(
        at: &[V3],
        moves: &[V3],
        support: f64,
        near: f64,
        begin: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Radial, FollowFault> {
        if at.is_empty() || at.len() != moves.len() {
            return Err(FollowFault::Places);
        }
        let linear = Linear::nearest(Span::of(at), at, moves);
        let rest: Vec<V3> = at
            .iter()
            .zip(moves)
            .map(|(p, d)| sub(*d, linear.at(*p)))
            .collect();
        let mut out = Radial {
            // A single point has no size.
            support: if support > 0.0 { support } else { 1.0 },
            centres: Vec::new(),
            weights: Vec::new(),
            linear,
        };
        // All of it is linear: nothing is left but rounding.
        let largest = |all: &[V3]| crate::largest(all.iter().map(|d| norm(*d)));
        if largest(&rest) <= 1e-13 * (largest(moves) + largest(at)) {
            return Ok(out);
        }
        let mut factor = Factor {
            support: out.support,
            centres: Vec::new(),
            rows: Vec::new(),
        };
        let mut taken: Vec<usize> = Vec::new();
        let mut next: Vec<usize> = out.linear.span.corners.clone();
        let more: Vec<usize> = (0..begin.min(at.len()))
            .filter(|i| !next.contains(i))
            .collect();
        next.extend(more);
        loop {
            let before = taken.len();
            for (i, p) in next.iter().enumerate() {
                if i % 32 == 0 && stopped() {
                    return Err(FollowFault::Stopped);
                }
                if factor.take(at[*p]) {
                    taken.push(*p);
                }
            }
            if taken.len() == before || taken.len() > MOST {
                return Err(FollowFault::TooMany);
            }
            let correction = out.fitted(&factor, &taken, &rest);
            if begin >= at.len() {
                return Ok(out.with(correction));
            }
            let mut left: Vec<(f64, usize)> = Vec::with_capacity(at.len());
            for (i, (p, d)) in at.iter().zip(&rest).enumerate() {
                if i % 256 == 0 && stopped() {
                    return Err(FollowFault::Stopped);
                }
                let own = out.functions_at(*p, &correction);
                left.push((norm(sub(*d, own)), i));
            }
            left.sort_by(|a, b| b.0.total_cmp(&a.0));
            if left[0].0 <= near {
                return Ok(out.with(correction));
            }
            next = worst(&left, at, taken.len());
        }
    }

    /// The weights at `factor`'s points, and a linear part, that meet `rest` at them.
    fn fitted(&mut self, factor: &Factor, taken: &[usize], rest: &[V3]) -> [V3; 4] {
        let span = &self.linear.span;
        let count = span.count();
        let terms: Vec<[f64; 4]> = factor.centres.iter().map(|p| span.terms(*p)).collect();
        let column = |of: &dyn Fn(usize) -> f64| {
            let mut own: Vec<f64> = (0..taken.len()).map(of).collect();
            factor.solve(&mut own);
            own
        };
        let moves: [Vec<f64>; 3] = std::array::from_fn(|d| column(&|i| rest[taken[i]][d]));
        let ones: Vec<Vec<f64>> = (0..count).map(|k| column(&|i| terms[i][k])).collect();
        let mut table = [[0.0; 7]; 4];
        for (i, t) in terms.iter().enumerate() {
            for (row, a) in table.iter_mut().zip(t).take(count) {
                for (x, b) in row.iter_mut().zip(&ones) {
                    *x += a * b[i];
                }
                for (x, b) in row[4..].iter_mut().zip(&moves) {
                    *x += a * b[i];
                }
            }
        }
        let linear = solved(table, count);
        self.centres.clone_from(&factor.centres);
        self.weights = (0..taken.len())
            .map(|i| {
                std::array::from_fn(|d| {
                    let told = ones.iter().zip(&linear).map(|(b, l)| b[i] * l[d]);
                    moves[d][i] - told.sum::<f64>()
                })
            })
            .collect();
        linear
    }

    fn with(mut self, correction: [V3; 4]) -> Radial {
        for (own, more) in self.linear.by_term.iter_mut().zip(correction) {
            add(own, 1.0, more);
        }
        self
    }

    fn functions_at(&self, p: V3, linear: &[V3; 4]) -> V3 {
        let mut out = [0.0; 3];
        for (t, by) in self.linear.span.terms(p).iter().zip(linear) {
            add(&mut out, *t, *by);
        }
        for (c, w) in self.centres.iter().zip(&self.weights) {
            add(&mut out, function(norm(sub(p, *c)) / self.support), *w);
        }
        out
    }

    /// The move of `p`.
    pub fn at(&self, p: V3) -> V3 {
        self.functions_at(p, &self.linear.by_term)
    }

    /// How many functions there are.
    pub fn count(&self) -> usize {
        self.centres.len()
    }
}

/// The next points to take, worst first: a quarter more at a time, those with at least
/// half of the largest rest, and none beside another one taken now.
fn worst(left: &[(f64, usize)], at: &[V3], count: usize) -> Vec<usize> {
    let most = (count / 4).max(4);
    let apart = super::reach(at) / (count.max(4) as f64).sqrt();
    let mut out: Vec<usize> = Vec::new();
    for (rest, i) in left {
        if out.len() >= most || *rest < 0.5 * left[0].0 {
            break;
        }
        let beside = |k: &usize| norm(sub(at[*i], at[*k])) < apart;
        if !out.iter().any(beside) {
            out.push(*i);
        }
    }
    out
}
