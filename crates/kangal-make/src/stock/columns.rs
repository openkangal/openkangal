// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many pieces: the plan with parts of stocks allowed, its fillings made as they are
//! needed, tells the least that has to be bought; rounded down and filled up it gives
//! a plan.

use super::{search, Job, ROOM};

/// Kinds of pieces and rounds up to which it is tried.
const KINDS: usize = 120;
const ROUNDS: usize = 3000;
/// Fillings looked at for one new column.
const LOOKED: usize = 200_000;

/// The better of `start` and the plan it makes, and the length below which there is
/// none (0: nothing is known).
pub(super) fn plan(job: &Job, start: Vec<Vec<usize>>) -> (Vec<Vec<usize>>, f64) {
    let few = job.take.len() <= KINDS;
    let Some(relaxed) = few.then(|| relaxed(job)).flatten() else {
        return (start, 0.0);
    };
    let mut left = job.count.clone();
    let mut whole: Vec<Vec<usize>> = Vec::new();
    for (column, x) in &relaxed.columns {
        for _ in 0..(x + 1e-9).floor() as usize {
            // A column may have more of a piece than is still wanted.
            let own: Vec<usize> = column.iter().zip(&left).map(|(a, l)| *a.min(l)).collect();
            if own.iter().all(|n| *n == 0) {
                break;
            }
            left.iter_mut().zip(&own).for_each(|(l, n)| *l -= n);
            whole.push(own);
        }
    }
    let (rest, _) = search::best(job, &left, job.quick(&left));
    whole.extend(rest);
    let better = job.cost(&whole) < job.cost(&start) - ROOM;
    let least = match job.stocks[..] {
        // Whole stocks of one length.
        [[_, length]] => ((relaxed.bound - ROOM) / length).ceil() * length,
        _ => relaxed.bound,
    };
    (if better { whole } else { start }, least)
}

struct Relaxed {
    /// Fillings with how often each is cut, parts allowed.
    columns: Vec<(Vec<usize>, f64)>,
    /// The least length.
    bound: f64,
}

/// A stock full of piece `i` alone, the cheapest by the piece, and its length.
fn full_of(job: &Job, i: usize) -> Option<(Vec<usize>, f64)> {
    let many = |s: &[f64; 2]| ((s[0] + ROOM) / job.take[i]).floor();
    let fits = job.stocks.iter().filter(|s| many(s) >= 1.0);
    let best = fits.min_by(|a, b| (a[1] / many(a)).total_cmp(&(b[1] / many(b))))?;
    let mut column = vec![0; job.take.len()];
    column[i] = many(best) as usize;
    Some((column, best[1]))
}

fn relaxed(job: &Job) -> Option<Relaxed> {
    let m = job.take.len();
    let mut basis: Vec<(Vec<usize>, f64)> =
        (0..m).map(|i| full_of(job, i)).collect::<Option<_>>()?;
    let want: Vec<f64> = job.count.iter().map(|n| *n as f64).collect();
    let mut bound = 0.0f64;
    for _ in 0..ROUNDS {
        let by_piece = |i: usize, j: usize| basis[j].0[i] as f64;
        let times = solve(m, by_piece, &want)?;
        let cost: Vec<f64> = basis.iter().map(|b| b.1).collect();
        let worth = solve(m, |i, j| basis[i].0[j] as f64, &cost)?;
        // The filling worth most against what its stock costs.
        let mut ratio = 0.0;
        let mut enter: Option<(Vec<usize>, f64)> = None;
        for [room, length] in &job.stocks {
            let (value, column) = fullest(job, &worth, *room)?;
            if value / length > ratio {
                ratio = value / length;
                enter = Some((column, *length));
            }
        }
        // The worths divided by the ratio are a bound at any time (Farley 1990).
        let gain: f64 = worth.iter().zip(&want).map(|(y, n)| y * n).sum();
        bound = bound.max(gain / ratio.max(1.0));
        let (column, length) = enter?;
        if ratio <= 1.0 + 1e-9 {
            let columns = basis.into_iter().map(|b| b.0).zip(times).collect();
            return Some(Relaxed { columns, bound });
        }
        let entering: Vec<f64> = column.iter().map(|n| *n as f64).collect();
        let step = solve(m, by_piece, &entering)?;
        let out = (0..m)
            .filter(|i| step[*i] > 1e-9)
            .min_by(|a, b| (times[*a] / step[*a]).total_cmp(&(times[*b] / step[*b])))?;
        basis[out] = (column, length);
    }
    None
}

/// Looks for the filling worth most.
struct Look<'a> {
    job: &'a Job,
    worth: &'a [f64],
    /// The pieces, those worth most for their length first.
    order: Vec<usize>,
    best: (f64, Vec<usize>),
    looked: usize,
}

impl Look<'_> {
    fn go(&mut self, at: usize, room: f64, value: f64, own: &mut [usize]) {
        self.looked += 1;
        if value > self.best.0 + 1e-12 {
            self.best = (value, own.to_vec());
        }
        let Some(&i) = self.order.get(at) else {
            return;
        };
        let (take, worth) = (self.job.take[i], self.worth[i]);
        // Those that follow are worth no more for their length.
        let hope = value + room.max(0.0) * worth / take;
        if hope <= self.best.0 + 1e-12 || self.looked > LOOKED {
            return;
        }
        let fits = ((room + ROOM) / take).floor().max(0.0) as usize;
        for n in (0..=fits.min(self.job.count[i])).rev() {
            own[i] = n;
            let n = n as f64;
            self.go(at + 1, room - n * take, value + n * worth, own);
        }
        own[i] = 0;
    }
}

/// The filling of `room` worth most, no piece more often than it is wanted; `None`:
/// too many to look at.
fn fullest(job: &Job, worth: &[f64], room: f64) -> Option<(f64, Vec<usize>)> {
    let mut order: Vec<usize> = (0..worth.len()).filter(|i| worth[*i] > 0.0).collect();
    let rate = |i: &usize| worth[*i] / job.take[*i];
    order.sort_by(|a, b| rate(b).total_cmp(&rate(a)));
    let mut look = Look {
        job,
        worth,
        order,
        best: (0.0, vec![0; worth.len()]),
        looked: 0,
    };
    look.go(0, room, 0.0, &mut vec![0; worth.len()]);
    (look.looked <= LOOKED).then_some(look.best)
}

/// `a x = b` by elimination with the greatest pivot.
fn solve(m: usize, a: impl Fn(usize, usize) -> f64, b: &[f64]) -> Option<Vec<f64>> {
    let row = |i: usize| (0..m).map(|j| a(i, j)).chain([b[i]]).collect();
    let mut rows: Vec<Vec<f64>> = (0..m).map(row).collect();
    for k in 0..m {
        let top = (k..m).max_by(|p, q| rows[*p][k].abs().total_cmp(&rows[*q][k].abs()))?;
        rows.swap(k, top);
        if rows[k][k].abs() < 1e-12 {
            return None;
        }
        let (above, below) = rows.split_at_mut(k + 1);
        let pivot = &above[k];
        for row in below {
            let f = row[k] / pivot[k];
            if f != 0.0 {
                let both = row[k..].iter_mut().zip(&pivot[k..]);
                both.for_each(|(r, p)| *r -= f * p);
            }
        }
    }
    let mut x = vec![0.0; m];
    for i in (0..m).rev() {
        let known: f64 = (i + 1..m).map(|j| rows[i][j] * x[j]).sum();
        x[i] = (rows[i][m] - known) / rows[i][i];
    }
    Some(x)
}
