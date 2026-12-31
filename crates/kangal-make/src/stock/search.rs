// SPDX-License-Identifier: AGPL-3.0-or-later
//! All fillings one after the other, for few pieces.

use super::{Job, ROOM};

/// Fillings looked at before the search gives up.
const MOST: usize = 400_000;

struct Search<'a> {
    job: &'a Job,
    best: Vec<Vec<usize>>,
    cost: f64,
    looked: usize,
}

/// The best plan for `count` that is found, `start` being one, and whether nothing
/// can be better.
pub(super) fn best(job: &Job, count: &[usize], start: Vec<Vec<usize>>) -> (Vec<Vec<usize>>, bool) {
    let mut s = Search {
        job,
        cost: job.cost(&start),
        best: start,
        looked: 0,
    };
    s.go(&mut count.to_vec(), 0.0, &mut Vec::new());
    (s.best, s.looked < MOST)
}

impl Search<'_> {
    fn go(&mut self, left: &mut [usize], cost: f64, made: &mut Vec<Vec<usize>>) {
        if cost + self.job.least(left) >= self.cost - ROOM {
            return;
        }
        // The longest piece left has to go somewhere: into this stock.
        let Some(first) = left.iter().position(|n| *n > 0) else {
            self.cost = cost;
            self.best.clone_from(made);
            return;
        };
        for stock in 0..self.job.stocks.len() {
            let [room, length] = self.job.stocks[stock];
            let room = room - self.job.take[first];
            if room < -ROOM {
                continue;
            }
            let mut own = vec![0; left.len()];
            own[first] = 1;
            left[first] -= 1;
            self.fill(first, [room, cost + length], &mut own, left, made);
            left[first] += 1;
        }
    }

    /// Every filling with `own` in it and pieces from `at` on, the fullest first; one
    /// with room for a piece that is left is never better than with it.
    fn fill(
        &mut self,
        at: usize,
        [room, cost]: [f64; 2],
        own: &mut Vec<usize>,
        left: &mut [usize],
        made: &mut Vec<Vec<usize>>,
    ) {
        if self.looked >= MOST {
            return;
        }
        if at == left.len() {
            self.looked += 1;
            let mut rest = left.iter().zip(&self.job.take);
            if !rest.any(|(n, take)| *n > 0 && *take <= room + ROOM) {
                made.push(own.clone());
                self.go(left, cost, made);
                made.pop();
            }
            return;
        }
        let take = self.job.take[at];
        let fits = ((room + ROOM) / take).floor().max(0.0) as usize;
        for n in (0..=fits.min(left[at])).rev() {
            own[at] += n;
            left[at] -= n;
            self.fill(at + 1, [room - n as f64 * take, cost], own, left, made);
            own[at] -= n;
            left[at] += n;
        }
    }
}
