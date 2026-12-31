// SPDX-License-Identifier: AGPL-3.0-or-later
//! The method of moving asymptotes: the least of a function under several
//! limits. In each round all functions are replaced by sums of `p / (U − x)`
//! and `q / (x − L)` that touch them at the present point; that problem is
//! solved exactly over its few multipliers (Svanberg, "The method of moving
//! asymptotes", 1987; the bounds and constants follow his note "MMA and
//! GCMMA", 2007).

/// A function's value at the present point and its derivatives.
pub(crate) struct Slopes {
    pub value: f64,
    pub by: Vec<f32>,
}

/// What the method remembers between rounds.
pub(crate) struct Moving {
    before: Vec<f32>,
    two_before: Vec<f32>,
    /// How far the asymptotes lie from the present point.
    reach: Vec<f32>,
    price: Vec<f64>,
}

/// The numbers lie between 0 and 1.
const FIRST_REACH: f32 = 0.5;
const REACH: (f32, f32) = (0.01, 10.0);
/// Going over a limit costs this much; it lets a round start outside.
const PENALTY: f64 = 1000.0;

/// `p / (U − x) + q / (x − L)` for every number, for one function.
struct Hull {
    p: Vec<f32>,
    q: Vec<f32>,
}

/// The replaced problem at one choice of the multipliers.
struct Point {
    x: Vec<f32>,
    /// How far each limit is passed.
    over: Vec<f64>,
    dual: f64,
}

struct Replaced<'a> {
    from: &'a [f32],
    reach: &'a [f32],
    low: Vec<f32>,
    high: Vec<f32>,
    goal: Hull,
    limits: Vec<Hull>,
    room: Vec<f64>,
}

impl Moving {
    pub fn new(x: &[f32]) -> Moving {
        Moving {
            before: x.to_vec(),
            two_before: x.to_vec(),
            reach: vec![FIRST_REACH; x.len()],
            price: Vec::new(),
        }
    }

    /// New numbers for the least `goal` with every one of `limits` at most
    /// 0. No number moves by more than `way`.
    pub fn next(&mut self, x: &[f32], goal: &Slopes, limits: &[Slopes], way: f32) -> Vec<f32> {
        for (n, reach) in self.reach.iter_mut().enumerate() {
            let (now, last) = (x[n] - self.before[n], self.before[n] - self.two_before[n]);
            let turn = now * last;
            let factor = if turn > 0.0 {
                1.2
            } else if turn < 0.0 {
                0.7
            } else {
                1.0
            };
            *reach = (*reach * factor).clamp(REACH.0, REACH.1);
        }
        let problem = Replaced::new(x, &self.reach, goal, limits, way);
        self.price.resize(limits.len(), 1.0);
        let new = problem.solve(&mut self.price);
        self.two_before = std::mem::replace(&mut self.before, x.to_vec());
        new
    }
}

impl<'a> Replaced<'a> {
    fn new(
        x: &'a [f32],
        reach: &'a [f32],
        goal: &Slopes,
        limits: &[Slopes],
        way: f32,
    ) -> Replaced<'a> {
        let hull = |s: &Slopes| {
            let side = |up: f32| -> Vec<f32> {
                s.by.iter()
                    .zip(reach)
                    .map(|(d, r)| {
                        let own = (up * d).max(0.0);
                        let other = (-up * d).max(0.0);
                        r * r * (1.001 * own + 0.001 * other + 1e-5)
                    })
                    .collect()
            };
            Hull {
                p: side(1.0),
                q: side(-1.0),
            }
        };
        let goal = hull(goal);
        let hulls: Vec<Hull> = limits.iter().map(hull).collect();
        let room = hulls
            .iter()
            .zip(limits)
            .map(|(h, l)| {
                let at: f64 = (0..x.len())
                    .map(|n| f64::from(h.p[n] + h.q[n]) / f64::from(reach[n]))
                    .sum();
                at - l.value
            })
            .collect();
        let bound = |sign: f32| -> Vec<f32> {
            x.iter()
                .zip(reach)
                .map(|(x, r)| (x + sign * way.min(0.9 * r)).clamp(0.0, 1.0))
                .collect()
        };
        Replaced {
            from: x,
            reach,
            low: bound(-1.0),
            high: bound(1.0),
            goal,
            limits: hulls,
            room,
        }
    }

    fn at(&self, price: &[f64]) -> Point {
        let mut x = Vec::with_capacity(self.from.len());
        let mut sums = vec![0.0; price.len()];
        let mut dual = 0.0;
        for n in 0..self.from.len() {
            let (p, q) = self.weights(price, n);
            let (from, reach) = (f64::from(self.from[n]), f64::from(self.reach[n]));
            let (sp, sq) = (p.sqrt(), q.sqrt());
            // The least of the sum between the asymptotes.
            let best = from + reach * (sq - sp) / (sq + sp);
            let own = best.clamp(f64::from(self.low[n]), f64::from(self.high[n]));
            let (up, down) = (1.0 / (from + reach - own), 1.0 / (own - from + reach));
            dual += p * up + q * down;
            for (s, h) in sums.iter_mut().zip(&self.limits) {
                *s += f64::from(h.p[n]) * up + f64::from(h.q[n]) * down;
            }
            x.push(own as f32);
        }
        let mut over = Vec::with_capacity(price.len());
        for ((s, room), l) in sums.iter().zip(&self.room).zip(price) {
            let passed = (l - PENALTY).max(0.0);
            over.push(s - room - passed);
            dual -= l * room + 0.5 * passed * passed;
        }
        Point { x, over, dual }
    }

    fn weights(&self, price: &[f64], n: usize) -> (f64, f64) {
        let mut p = f64::from(self.goal.p[n]);
        let mut q = f64::from(self.goal.q[n]);
        for (l, h) in price.iter().zip(&self.limits) {
            p += l * f64::from(h.p[n]);
            q += l * f64::from(h.q[n]);
        }
        (p, q)
    }

    /// How fast the passed limits fall as the multipliers grow.
    fn bend(&self, price: &[f64], x: &[f32]) -> Vec<Vec<f64>> {
        let m = price.len();
        let mut out = vec![vec![0.0; m]; m];
        for (n, &x) in x.iter().enumerate() {
            if x <= self.low[n] || x >= self.high[n] {
                continue;
            }
            let (p, q) = self.weights(price, n);
            let away = f64::from(x) - f64::from(self.from[n]);
            let reach = f64::from(self.reach[n]);
            let (up, down) = (1.0 / (reach - away), 1.0 / (reach + away));
            let curve = 2.0 * (p * up.powi(3) + q * down.powi(3));
            let slope = |h: &Hull| f64::from(h.p[n]) * up * up - f64::from(h.q[n]) * down * down;
            for (r, a) in out.iter_mut().zip(&self.limits) {
                for (v, b) in r.iter_mut().zip(&self.limits) {
                    *v += slope(a) * slope(b) / curve;
                }
            }
        }
        for (n, l) in price.iter().enumerate() {
            if *l > PENALTY {
                out[n][n] += 1.0;
            }
        }
        out
    }

    /// The multipliers by Newton steps that never fall below 0; returns the
    /// numbers.
    fn solve(&self, price: &mut [f64]) -> Vec<f32> {
        let mut here = self.at(price);
        for _ in 0..80 {
            let active: Vec<usize> = (0..price.len())
                .filter(|&n| price[n] > 0.0 || here.over[n] > 0.0)
                .collect();
            let left = active
                .iter()
                .map(|&n| here.over[n].abs())
                .fold(0.0, f64::max);
            if left < 1e-7 {
                break;
            }
            let bend = self.bend(price, &here.x);
            let mut step = newton(&bend, &here.over, &active);
            // Where every number is at a bound the bend says nothing: go on
            // by tens.
            for (s, &n) in step.iter_mut().zip(&active) {
                *s = s.min(10.0 * price[n].max(0.1));
            }
            let mut part = 1.0;
            let better = loop {
                let mut tried = price.to_vec();
                for (&n, s) in active.iter().zip(&step) {
                    tried[n] = (price[n] + part * s).max(0.0);
                }
                let there = self.at(&tried);
                if there.dual > here.dual {
                    price.copy_from_slice(&tried);
                    break Some(there);
                }
                part *= 0.25;
                if part < 1e-8 {
                    break None;
                }
            };
            match better.or_else(|| self.alone(price, &here, &bend, &active)) {
                Some(there) => here = there,
                None => break,
            }
        }
        here.x
    }

    /// One multiplier goes up or down by itself, that of the limit farthest off
    /// first. Of two limits the joined step can lead nowhere: when one of them
    /// hardly bends, the step is cut short in that one alone and points
    /// elsewhere.
    fn alone(
        &self,
        price: &mut [f64],
        here: &Point,
        bend: &[Vec<f64>],
        active: &[usize],
    ) -> Option<Point> {
        let mut order = active.to_vec();
        order.sort_by(|&a, &b| here.over[b].abs().total_cmp(&here.over[a].abs()));
        for n in order {
            let most = 10.0 * price[n].max(0.1);
            let step = (here.over[n] / (bend[n][n] + 1e-12)).min(most);
            let mut part = 1.0;
            while part >= 1e-8 {
                let mut tried = price.to_vec();
                tried[n] = (price[n] + part * step).max(0.0);
                let there = self.at(&tried);
                if there.dual > here.dual {
                    price.copy_from_slice(&tried);
                    return Some(there);
                }
                part *= 0.25;
            }
        }
        None
    }
}

/// Solves `bend · step = over` for the active limits, with a little added
/// where the matrix has nothing.
fn newton(bend: &[Vec<f64>], over: &[f64], active: &[usize]) -> Vec<f64> {
    let m = active.len();
    let largest = active.iter().map(|&n| bend[n][n]).fold(0.0, f64::max);
    let mut a: Vec<Vec<f64>> = active
        .iter()
        .map(|&r| {
            let mut row: Vec<f64> = active.iter().map(|&c| bend[r][c]).collect();
            row.push(over[r]);
            row
        })
        .collect();
    for (n, row) in a.iter_mut().enumerate() {
        row[n] += 1e-9 * largest + 1e-12;
    }
    for c in 0..m {
        let (above, below) = a.split_at_mut(c + 1);
        let pivot = &above[c];
        for row in below {
            let f = row[c] / pivot[c];
            for (v, p) in row.iter_mut().zip(pivot).skip(c) {
                *v -= f * p;
            }
        }
    }
    let mut out = vec![0.0; m];
    for r in (0..m).rev() {
        let known: f64 = (r + 1..m).map(|c| a[r][c] * out[c]).sum();
        out[r] = (a[r][m] - known) / a[r][r];
    }
    out
}
