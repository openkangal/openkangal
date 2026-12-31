// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rotor in its lowest modes at rest, and one step of its way.

use super::push::Pushed;
use super::schedule::Moment;
use super::small::solve;
use crate::matrices::Matrices;
use crate::whirl::AtRest;
use crate::{Housing, Rotor, RotorError};
use faer::Mat;

/// Modes up to so many times the quickest thing that drives it are followed.
const BEYOND: f64 = 12.0;
/// At least and at most so many of them.
const COUNT: [usize; 2] = [8, 60];

/// A square table row by row.
type Table = Vec<f64>;

pub(super) struct Reduced<'r> {
    rotor: &'r Rotor,
    /// Unknowns of the modes.
    count: usize,
    first: f64,
    /// `x` and `y` of every station in each mode.
    shapes: Vec<[Vec<f64>; 2]>,
    /// What each bearing sees of each mode: ways along `x` and `y`, slopes in
    /// both.
    seen: Vec<[Vec<f64>; 4]>,
    /// The shaft alone at rest, and what a speed of 1 adds.
    damping: [Table; 2],
    stiffness: [Table; 2],
    /// What a base that speeds up by 1 along `x` and `y` does.
    base: [Vec<f64>; 2],
    q: Vec<f64>,
    v: Vec<f64>,
    a: Vec<f64>,
    ways: Vec<[f64; 2]>,
    /// To work in.
    c: Table,
    k: Table,
    left: Table,
    right: Vec<f64>,
}

impl<'r> Reduced<'r> {
    /// For speeds up to `highest`, and for pushes of the frequency `quick`,
    /// both rad/s.
    pub fn of(rotor: &'r Rotor, highest: f64, quick: f64) -> Result<Reduced<'r>, RotorError> {
        let whole = rotor.matrices(highest)?;
        let rest = AtRest::of(&whole)?;
        let within = BEYOND * highest.max(quick).max(rest.omega[0]);
        let wanted = rest.omega.iter().filter(|w| **w <= within).count();
        let [least, most] = COUNT;
        let count = wanted.clamp(least, most).min(rest.omega.len());
        let bare = Rotor {
            bearings: Vec::new(),
            housing: rotor.housing.clone().map(|h| Housing {
                seats: Vec::new(),
                ..h
            }),
            ..rotor.clone()
        };
        let [still, turning] = [bare.matrices(0.0)?, bare.matrices(1.0)?];
        let in_modes = |m: &dyn Fn(usize, usize) -> f64| -> Table {
            let n = whole.mass.nrows();
            let own = Mat::from_fn(n, n, m);
            let own = rest.p.transpose() * &own * &rest.p;
            let all = (0..count).flat_map(|i| (0..count).map(move |j| (i, j)));
            all.map(|at| own[at]).collect()
        };
        let damping = in_modes(&|i, j| still.damping[(i, j)]);
        let stiffness = in_modes(&|i, j| still.stiffness[(i, j)]);
        let more = |of: fn(&Matrices) -> &Mat<f64>| {
            in_modes(&|i, j| of(&turning)[(i, j)] - of(&still)[(i, j)])
        };
        let by_speed = [more(|m| &m.damping), more(|m| &m.stiffness)];
        let [damping_by_speed, stiffness_by_speed] = by_speed;
        let plane = rotor.plane();
        let stations = rotor.stations.len();
        let shape = |s: usize| {
            [0, plane].map(|first| (0..count).map(|j| rest.p[(first + 2 * s, j)]).collect())
        };
        let seen = |b: usize| {
            rotor.seen(b).map(|row| {
                let of = |j: usize| -> f64 { row.iter().map(|(i, by)| by * rest.p[(*i, j)]).sum() };
                (0..count).map(of).collect()
            })
        };
        // The inertia against a base that goes along `x` or `y`.
        let base = [0, plane].map(|first| {
            let felt = |j: usize| -> f64 {
                let row = |i: usize| -> f64 {
                    (0..stations).map(|s| whole.mass[(i, first + 2 * s)]).sum()
                };
                (0..2 * plane).map(|i| rest.p[(i, j)] * row(i)).sum()
            };
            (0..count).map(felt).collect()
        });
        let blank = || vec![0.0; count];
        let table = || vec![0.0; count * count];
        Ok(Reduced {
            rotor,
            count,
            first: rest.omega[0],
            shapes: (0..stations).map(shape).collect(),
            seen: (0..rotor.bearings.len()).map(seen).collect(),
            damping: [damping, damping_by_speed],
            stiffness: [stiffness, stiffness_by_speed],
            base,
            q: blank(),
            v: blank(),
            a: blank(),
            ways: vec![[0.0; 2]; stations],
            c: table(),
            k: table(),
            left: table(),
            right: blank(),
        })
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The lowest frequency at rest, rad/s.
    pub fn first(&self) -> f64 {
        self.first
    }

    pub fn ways(&self) -> &[[f64; 2]] {
        &self.ways
    }

    /// Damping and stiffness at `speed`.
    fn follow(&mut self, speed: f64) {
        let n = self.count;
        for (out, [still, turning]) in
            [(&mut self.c, &self.damping), (&mut self.k, &self.stiffness)]
        {
            for (o, (a, b)) in out.iter_mut().zip(still.iter().zip(turning)) {
                *o = a + speed * b;
            }
        }
        for (b, shape) in self.rotor.bearings.iter().zip(&self.seen) {
            let own = b.at(speed);
            for r in 0..4 {
                for c in 0..4 {
                    let (damping, stiffness) = match (r < 2, c < 2) {
                        (true, true) => (own.damping[r][c], own.stiffness[r][c]),
                        _ if r == c => (0.0, own.tilting),
                        _ => continue,
                    };
                    if damping == 0.0 && stiffness == 0.0 {
                        continue;
                    }
                    for i in 0..n {
                        for j in 0..n {
                            let both = shape[r][i] * shape[c][j];
                            self.c[i * n + j] += damping * both;
                            self.k[i * n + j] += stiffness * both;
                        }
                    }
                }
            }
        }
    }

    /// What pushes the modes at `m`, into `right`.
    fn push(&mut self, pushed: &Pushed, m: Moment) {
        self.right.fill(0.0);
        for (station, force) in pushed.forces(m) {
            for (shape, f) in self.shapes[station].iter().zip(force) {
                for (r, s) in self.right.iter_mut().zip(shape) {
                    *r += f * s;
                }
            }
        }
        for (felt, a) in self.base.iter().zip(pushed.base(m)) {
            for (r, b) in self.right.iter_mut().zip(felt) {
                *r -= a * b;
            }
        }
    }

    /// Starts in the steady swinging of the first speed; at rest from zero.
    pub fn start(&mut self, pushed: &Pushed, m: Moment) -> Result<(), RotorError> {
        let (n, w) = (self.count, m.speed);
        self.follow(w);
        if w > 0.0 {
            // q = a cos f + b sin f.
            let mut left = vec![0.0; 4 * n * n];
            let mut right = vec![0.0; 2 * n];
            for i in 0..n {
                for j in 0..n {
                    let own = self.k[i * n + j] - if i == j { w * w } else { 0.0 };
                    let lost = w * self.c[i * n + j];
                    left[i * 2 * n + j] = own;
                    left[i * 2 * n + n + j] = lost;
                    left[(n + i) * 2 * n + j] = -lost;
                    left[(n + i) * 2 * n + n + j] = own;
                }
            }
            for (station, both) in pushed.turning(w) {
                for (shape, [cos, sin]) in self.shapes[station].iter().zip(both) {
                    for (i, s) in shape.iter().enumerate() {
                        right[i] += cos * s;
                        right[n + i] += sin * s;
                    }
                }
            }
            if !solve(&mut left, &mut right) {
                return Err(RotorError::NoConvergence);
            }
            let (sin, cos) = m.angle.sin_cos();
            for i in 0..n {
                let [a, b] = [right[i], right[n + i]];
                self.q[i] = a * cos + b * sin;
                self.v[i] = w * (b * cos - a * sin);
            }
        }
        // The acceleration that is in balance with it.
        self.push(pushed, m);
        for i in 0..n {
            let row = i * n..(i + 1) * n;
            let felt = |table: &Table, by: &[f64]| -> f64 {
                table[row.clone()].iter().zip(by).map(|(t, v)| t * v).sum()
            };
            self.a[i] = self.right[i] - felt(&self.c, &self.v) - felt(&self.k, &self.q);
        }
        self.place();
        Ok(())
    }

    /// One step of `h` to the moment `m`: the mean of the accelerations at
    /// both ends acts all through it, the shaft is as it is at the end.
    pub fn advance(&mut self, h: f64, m: Moment, pushed: &Pushed) -> Result<(), RotorError> {
        let n = self.count;
        self.follow(m.speed);
        self.push(pushed, m);
        let (inertia, slowed) = (4.0 / (h * h), 2.0 / h);
        for i in 0..n {
            let mut sum = 0.0;
            for j in 0..n {
                let at = i * n + j;
                self.left[at] = slowed * self.c[at] + self.k[at];
                sum += self.c[at] * (slowed * self.q[j] + self.v[j]);
            }
            self.left[i * n + i] += inertia;
            sum += inertia * self.q[i] + 2.0 * slowed * self.v[i] + self.a[i];
            self.right[i] += sum;
        }
        if !solve(&mut self.left, &mut self.right) {
            return Err(RotorError::NoConvergence);
        }
        for i in 0..n {
            let (q, v, a) = (self.q[i], self.v[i], self.a[i]);
            let next = self.right[i];
            self.q[i] = next;
            self.a[i] = inertia * (next - q) - 2.0 * slowed * v - a;
            self.v[i] = slowed * (next - q) - v;
        }
        self.place();
        Ok(())
    }

    fn place(&mut self) {
        for (way, shape) in self.ways.iter_mut().zip(&self.shapes) {
            for (w, s) in way.iter_mut().zip(shape) {
                *w = s.iter().zip(&self.q).map(|(s, q)| s * q).sum();
            }
        }
    }

    /// What each bearing carries now.
    pub fn forces(&self, speed: f64) -> impl Iterator<Item = f64> + '_ {
        let bearings = self.rotor.bearings.iter().zip(&self.seen);
        bearings.map(move |(b, seen)| {
            let own = b.at(speed);
            let along =
                |i: usize, by: &[f64]| -> f64 { seen[i].iter().zip(by).map(|(s, v)| s * v).sum() };
            let quick = [0, 1].map(|i| along(i, &self.v));
            let way = [0, 1].map(|i| along(i, &self.q));
            let along = |i: usize| -> f64 {
                (0..2)
                    .map(|j| own.stiffness[i][j] * way[j] + own.damping[i][j] * quick[j])
                    .sum()
            };
            along(0).hypot(along(1))
        })
    }
}
