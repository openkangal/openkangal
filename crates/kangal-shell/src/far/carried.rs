// SPDX-License-Identifier: AGPL-3.0-or-later
//! An element carried along by a frame of its own: any element for small
//! motions then goes any way and turns any angle, as long as it is strained
//! little (Felippa and Haugen 2005; docs/design/shells-and-beams.md, "Bent far").
//!
//! The frame turns by `turned` from the drawn element. Seen from it the points
//! move and turn little: `own`, along the axes as drawn, in which the element
//! has its strains. What the element answers goes back through the same steps, so
//! it is in balance for any motion.

use super::turn::{from_spin, of_moment, skew, vector};
use glam::{DMat3, DQuat, DVec3};

/// A frame turned further than this against a point has too few elements.
const TOO_FAR: f64 = 2.6;

/// What an element pushes with against its unknowns, and its stiffness.
pub(super) struct Pushed {
    pub force: Vec<f64>,
    /// Row after row; symmetric.
    pub stiffness: Vec<f64>,
}

pub(super) struct Carried {
    count: usize,
    /// From the axes as drawn to those now.
    pub turned: DMat3,
    /// The middle of its points, as drawn and now.
    pub middle: [DVec3; 2],
    /// Displacement and turn of each point, seen from the frame.
    pub own: Vec<f64>,
    turns: Vec<DVec3>,
    /// The points from the middle, seen from the frame.
    arms: Vec<DVec3>,
    /// The spin of the frame, in the axes as drawn, for the displacement and the
    /// spin of each point.
    follows: Vec<[DMat3; 2]>,
}

/// The frame of a shell: its normal is square to `a` and `b`, the first axis
/// lies along `a`.
struct Flat {
    axes: DMat3,
    a: DVec3,
    b: DVec3,
}

/// Between which corners `a` and `b` go.
fn ways(count: usize) -> [[usize; 2]; 2] {
    match count {
        3 => [[0, 1], [0, 2]],
        _ => [[0, 2], [1, 3]],
    }
}

fn flat(x: &[DVec3]) -> Option<Flat> {
    let [a, b] = ways(x.len()).map(|[i, j]| x[j] - x[i]);
    let across = a.cross(b);
    let normal = across.try_normalize()?;
    if across.length() < 1e-6 * a.length() * b.length() {
        return None;
    }
    let first = a.normalize();
    let axes = DMat3::from_cols(first, normal.cross(first), normal);
    let back = axes.transpose();
    Some(Flat {
        axes,
        a: back * a,
        b: back * b,
    })
}

fn middle(x: &[DVec3]) -> DVec3 {
    x.iter().sum::<DVec3>() / x.len() as f64
}

impl Carried {
    /// A shell; `x` are its corners now, `drawn` as drawn. `None`: folded, or
    /// turned too far in itself.
    pub fn shell(drawn: &[DVec3], x: &[DVec3], turns: &[DQuat]) -> Option<Carried> {
        let (first, now) = (flat(drawn)?, flat(x)?);
        let det = now.a.x * now.b.y - now.a.y * now.b.x;
        let [a, b] = ways(x.len());
        let part = |way: [usize; 2], n: usize| {
            f64::from(u8::from(way[1] == n)) - f64::from(u8::from(way[0] == n))
        };
        let follows = (0..x.len()).map(|n| {
            let (sa, sb) = (part(a, n), part(b, n));
            // Rows: about the three axes of the frame.
            let own = DMat3::from_cols(
                DVec3::ZERO,
                DVec3::new(0.0, 0.0, sa / now.a.x),
                DVec3::new(
                    (now.a.x * sb - now.b.x * sa) / det,
                    (now.a.y * sb - now.b.y * sa) / det,
                    0.0,
                ),
            );
            [first.axes * own * first.axes.transpose(), DMat3::ZERO]
        });
        let follows = follows.collect();
        Carried::new([first.axes, now.axes], drawn, x, turns, follows)
    }

    /// A bar between two points with the direction `up` of its section, square to
    /// it as drawn.
    pub fn bar(drawn: [DVec3; 2], x: [DVec3; 2], turns: [DQuat; 2], up: DVec3) -> Option<Carried> {
        let axes = |along: DVec3, up: DVec3| -> Option<(DMat3, f64)> {
            let e1 = along.try_normalize()?;
            let square = up - e1 * up.dot(e1);
            let e3 = square.try_normalize()?;
            (square.length() > 0.1)
                .then(|| (DMat3::from_cols(e1, e3.cross(e1), e3), square.length()))
        };
        let up = up.normalize();
        let first = axes(drawn[1] - drawn[0], up)?.0;
        let ups = turns.map(|t| t * up);
        let mean = 0.5 * (ups[0] + ups[1]);
        let along = x[1] - x[0];
        let (now, square) = axes(along, mean)?;
        let length = along.length();
        let lean = mean.dot(now.x_axis) / square;
        let follows = [-1.0, 1.0].into_iter().zip(ups).map(|(sign, up)| {
            let by = sign / length;
            let moved = DMat3::from_cols(
                DVec3::ZERO,
                DVec3::new(lean * by, 0.0, by),
                DVec3::new(0.0, -by, 0.0),
            );
            // Only about the bar: half of the spin of each end.
            let half = now.transpose() * up.cross(now.y_axis) * (-0.5 / square);
            let spun = DMat3::from_cols(DVec3::X * half.x, DVec3::X * half.y, DVec3::X * half.z);
            let back = first.transpose();
            [first * moved * back, first * spun * back]
        });
        let follows = follows.collect();
        Carried::new([first, now], &drawn, &x, &turns, follows)
    }

    fn new(
        [first, now]: [DMat3; 2],
        drawn: &[DVec3],
        x: &[DVec3],
        turns: &[DQuat],
        follows: Vec<[DMat3; 2]>,
    ) -> Option<Carried> {
        let turned = now * first.transpose();
        let back = turned.transpose();
        let back_turn = DQuat::from_mat3(&back);
        let both = [middle(drawn), middle(x)];
        let arms: Vec<DVec3> = x.iter().map(|x| back * (*x - both[1])).collect();
        let turns: Vec<DVec3> = turns.iter().map(|t| vector(back_turn * *t)).collect();
        if !turns.iter().all(|t| t.length() < TOO_FAR) {
            return None;
        }
        let mut own = Vec::with_capacity(6 * x.len());
        for ((arm, drawn), t) in arms.iter().zip(drawn).zip(&turns) {
            own.extend((*arm - (*drawn - both[0])).to_array());
            own.extend(t.to_array());
        }
        Some(Carried {
            count: x.len(),
            turned,
            middle: both,
            own,
            turns,
            arms,
            follows,
        })
    }

    /// How the motion seen from the frame follows that of the points: rows of 3 by
    /// 3 for each pair of three unknowns.
    fn seen(&self, n: usize) -> Vec<f64> {
        let mut out = vec![0.0; n * n];
        (6 * self.count..n).for_each(|k| out[k * n + k] = 1.0);
        let share = 1.0 / self.count as f64;
        for a in 0..self.count {
            let arm = skew(self.arms[a]);
            for b in 0..self.count {
                let same = f64::from(u8::from(a == b));
                for (k, follows) in self.follows[b].iter().enumerate() {
                    let moved = DMat3::IDENTITY * if k == 0 { same - share } else { 0.0 };
                    let spun = DMat3::IDENTITY * if k == 1 { same } else { 0.0 };
                    put(
                        &mut out,
                        n,
                        [6 * a, 6 * b + 3 * k],
                        &(moved + arm * *follows),
                    );
                    put(&mut out, n, [6 * a + 3, 6 * b + 3 * k], &(spun - *follows));
                }
            }
        }
        out
    }

    /// Forces on the unknowns seen from the frame, as those on the points. They
    /// have the same work for any motion.
    pub fn out(&self, p: &[f64]) -> Vec<f64> {
        let mut f = self.balanced(p);
        self.to_space(&mut f);
        f
    }

    fn balanced(&self, p: &[f64]) -> Vec<f64> {
        let n = p.len();
        let mut turned = p.to_vec();
        for (a, t) in self.turns.iter().enumerate() {
            let m = DVec3::from_slice(&p[6 * a + 3..]);
            let own = from_spin(*t).transpose() * m;
            turned[6 * a + 3..6 * a + 6].copy_from_slice(&own.to_array());
        }
        let seen = self.seen(n);
        let mut out = vec![0.0; n];
        for (row, p) in seen.chunks_exact(n).zip(&turned) {
            out.iter_mut().zip(row).for_each(|(o, s)| *o += s * p);
        }
        out
    }

    fn to_space(&self, f: &mut [f64]) {
        for three in f[..6 * self.count].chunks_exact_mut(3) {
            let own = self.turned * DVec3::from_slice(three);
            three.copy_from_slice(&own.to_array());
        }
    }

    /// The answer `p` with its stiffness `k` over the unknowns seen from the frame,
    /// as those over the points. Unknowns after those of the points stay.
    pub fn push(&self, p: &[f64], mut k: Vec<f64>) -> Pushed {
        let n = p.len();
        // Vectors of turns into spins.
        for (a, t) in self.turns.iter().enumerate() {
            let (h, at) = (from_spin(*t), 6 * a + 3);
            for row in k.chunks_exact_mut(n) {
                let own = h.transpose() * DVec3::from_slice(&row[at..]);
                row[at..at + 3].copy_from_slice(&own.to_array());
            }
        }
        for (a, t) in self.turns.iter().enumerate() {
            let (h, at) = (from_spin(*t), 6 * a + 3);
            for c in 0..n {
                let own = DVec3::new(k[at * n + c], k[(at + 1) * n + c], k[(at + 2) * n + c]);
                let own = h.transpose() * own;
                (0..3).for_each(|i| k[(at + i) * n + c] = own[i]);
            }
            let m = DVec3::from_slice(&p[at..]);
            add(&mut k, n, [at, at], &of_moment(*t, m));
        }
        let seen = self.seen(n);
        let mut out = product_transposed(&seen, &product(&k, &seen, n), n);
        let mut force = self.balanced(p);
        // The forces turn with the frame.
        let three = |v: usize| skew(DVec3::from_slice(&force[v..]));
        let turning: Vec<DMat3> = (0..2 * self.count).map(|v| three(3 * v)).collect();
        for (i, own) in turning.iter().enumerate() {
            for (b, follows) in self.follows.iter().enumerate() {
                for (k, follows) in follows.iter().enumerate() {
                    add(&mut out, n, [3 * i, 6 * b + 3 * k], &-(*own * *follows));
                }
            }
        }
        // `Gᵀ Fᵀ P`, with the forces alone.
        for c in 0..n {
            let mut lever = DVec3::ZERO;
            for a in 0..self.count {
                let at = |i: usize| seen[(6 * a + i) * n + c];
                lever += turning[2 * a].transpose() * DVec3::new(at(0), at(1), at(2));
            }
            for (b, follows) in self.follows.iter().enumerate() {
                for (k, follows) in follows.iter().enumerate() {
                    let own = follows.transpose() * lever;
                    (0..3).for_each(|i| out[(6 * b + 3 * k + i) * n + c] -= own[i]);
                }
            }
        }
        for i in 0..n {
            for j in 0..i {
                let mean = 0.5 * (out[i * n + j] + out[j * n + i]);
                (out[i * n + j], out[j * n + i]) = (mean, mean);
            }
        }
        self.turn_both(&mut out, n);
        self.to_space(&mut force);
        Pushed {
            force,
            stiffness: out,
        }
    }

    fn turn_both(&self, k: &mut [f64], n: usize) {
        let blocks = 2 * self.count;
        for row in k.chunks_exact_mut(n) {
            for three in row[..3 * blocks].chunks_exact_mut(3) {
                let own = self.turned * DVec3::from_slice(three);
                three.copy_from_slice(&own.to_array());
            }
        }
        for b in 0..blocks {
            for c in 0..n {
                let at = |i: usize| (3 * b + i) * n + c;
                let own = self.turned * DVec3::new(k[at(0)], k[at(1)], k[at(2)]);
                (0..3).for_each(|i| k[at(i)] = own[i]);
            }
        }
    }
}

fn put(out: &mut [f64], n: usize, [r, c]: [usize; 2], m: &DMat3) {
    for i in 0..3 {
        for j in 0..3 {
            out[(r + i) * n + c + j] = m.col(j)[i];
        }
    }
}

pub(super) fn add(out: &mut [f64], n: usize, [r, c]: [usize; 2], m: &DMat3) {
    for i in 0..3 {
        for j in 0..3 {
            out[(r + i) * n + c + j] += m.col(j)[i];
        }
    }
}

/// `a b`.
fn product(a: &[f64], b: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for (out, row) in out.chunks_exact_mut(n).zip(a.chunks_exact(n)) {
        for (a, b) in row.iter().zip(b.chunks_exact(n)) {
            if *a != 0.0 {
                out.iter_mut().zip(b).for_each(|(o, b)| *o += a * b);
            }
        }
    }
    out
}

/// `aᵀ b`.
fn product_transposed(a: &[f64], b: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for (a, b) in a.chunks_exact(n).zip(b.chunks_exact(n)) {
        for (out, a) in out.chunks_exact_mut(n).zip(a) {
            if *a != 0.0 {
                out.iter_mut().zip(b).for_each(|(o, b)| *o += a * b);
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "carried_tests.rs"]
mod tests;
