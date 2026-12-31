// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of every tetrahedron of the lattice that lies inside, as
//! tetrahedra. A side with four corners is split by a rule both its
//! neighbours know, so the mesh closes.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use super::lattice::{Cutting, Level};
use crate::predicates::{dihedral_range, volume6};
use crate::{HashMap, MeshError, MeshOptions};
use glam::DVec3;
use kangal_field::{TET_EDGES, TET_FACES};

/// Corners and tetrahedra, those the right way round.
#[derive(Clone, Default)]
pub(super) struct Tets {
    pub points: Vec<DVec3>,
    pub tets: Vec<[u32; 4]>,
}

/// The six orders of three corners.
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
/// The smallest sine of an angle between two sides that an element without a
/// corner inside may have; those of the others are guaranteed: 9.3 degrees.
const LEAST_SINE: f64 = 0.16;

type Pair = (u32, u32);

fn pair(a: u32, b: u32) -> Pair {
    (a.min(b), a.max(b))
}

/// The three tetrahedra of a wedge between the triangles `x` and `y` whose
/// sides are split by `lines`; `None` when these run in a circle.
fn wedge(x: [u32; 3], y: [u32; 3], mut lines: [Pair; 3]) -> Option<[[u32; 4]; 3]> {
    lines.sort_unstable();
    ORDERS.iter().find_map(|o| {
        let [x0, x1, x2] = o.map(|i| x[i]);
        let [y0, y1, y2] = o.map(|i| y[i]);
        let mut own = [pair(x0, y1), pair(x0, y2), pair(x1, y2)];
        own.sort_unstable();
        (own == lines).then_some([[x0, x1, x2, y2], [x0, x1, y1, y2], [x0, y0, y1, y2]])
    })
}

impl Cutting {
    /// The line that splits the side `a`, `b`, cut of `b n`, cut of `a n`.
    fn split(&self, a: u32, b: u32, n: u32) -> Pair {
        let (cut_a, cut_b) = (self.between(a, n), self.between(b, n));
        if self.is_long(a, n) {
            return pair(b, cut_a);
        }
        if self.is_long(b, n) {
            return pair(a, cut_b);
        }
        let (at, to) = (self.lattice.steps(a), self.lattice.steps(n));
        let above = (0..3).filter(|&i| at[i] > to[i]).count();
        let of_centres = at[0] % 2 == 1;
        if (above % 2 == 1) != of_centres {
            pair(a, cut_b)
        } else {
            pair(b, cut_a)
        }
    }

    /// The worst sine of the angles between the sides of `t`.
    fn sine(&self, t: &[u32; 4]) -> f64 {
        let (low, high) = dihedral_range(t.map(|v| self.place(v)));
        low.to_radians().sin().min(high.to_radians().sin())
    }

    /// The pieces of `t` that lie inside.
    fn inside_of(&self, t: [u32; 4], out: &mut Vec<[u32; 4]>) {
        let of = |s: i8| {
            t.iter()
                .copied()
                .filter(move |v| self.signs[*v as usize] == s)
        };
        let mut all = [0; 4];
        // Those inside first, then those on the skin, then those outside.
        for (to, v) in all.iter_mut().zip(of(1).chain(of(0)).chain(of(-1))) {
            *to = v;
        }
        let [a, b, c, d] = all;
        match (of(1).count(), of(-1).count()) {
            (0, _) => {}
            (_, 0) => out.push(t),
            (1, outside) => {
                // The corners outside give way to the cuts.
                let from = 4 - outside;
                let piece = std::array::from_fn(|i| match i < from {
                    true => all[i],
                    false => self.between(a, all[i]),
                });
                out.push(piece);
            }
            (2, 1) => {
                // `c` lies on the skin.
                let line = self.split(a, b, d);
                let ring = [a, b, self.between(a, d), self.between(b, d)];
                let rest = ring.into_iter().filter(|v| *v != line.0 && *v != line.1);
                out.extend(rest.map(|v| [c, line.0, line.1, v]));
            }
            (3, _) => {
                let lines = [
                    self.split(a, b, d),
                    self.split(b, c, d),
                    self.split(a, c, d),
                ];
                let cuts = [a, b, c].map(|v| self.between(v, d));
                out.extend(wedge([a, b, c], cuts, lines).into_iter().flatten());
            }
            _ => {
                let x = [a, self.between(a, c), self.between(a, d)];
                let y = [b, self.between(b, c), self.between(b, d)];
                let (one, two) = (self.split(a, b, c), self.split(a, b, d));
                // The side with the four cuts lies on the skin: nobody else
                // has to know how it is split.
                let free = [pair(x[1], y[2]), pair(x[2], y[1])];
                let ways = free.into_iter().filter_map(|l| wedge(x, y, [one, two, l]));
                let worst = |w: &[[u32; 4]; 3]| {
                    let all = w.iter().map(|t| self.sine(t));
                    all.fold(f64::INFINITY, f64::min)
                };
                let best = ways.max_by(|a, b| worst(a).total_cmp(&worst(b)));
                out.extend(best.into_iter().flatten());
            }
        }
    }

    /// The elements, with their corners counted anew.
    pub fn elements(&self, level: &impl Level, opts: &MeshOptions) -> Result<Tets, MeshError> {
        let (mut inside, mut flat) = (Vec::new(), Vec::new());
        self.lattice.tets(|t| {
            if t.iter().all(|v| self.signs[*v as usize] == 0) {
                flat.push(t);
            } else {
                self.inside_of(t, &mut inside);
            }
        });
        opts.check_stop()?;
        self.fill(level, &flat, &mut inside);
        let mut out = Tets::default();
        let mut own: HashMap<u32, u32> = HashMap::default();
        for t in inside {
            let mut t = t.map(|v| {
                *own.entry(v).or_insert_with(|| {
                    out.points.push(self.place(v));
                    out.points.len() as u32 - 1
                })
            });
            let [a, b, c, d] = t.map(|v| out.points[v as usize]);
            let volume = volume6(a, b, c, d);
            if volume < 0.0 {
                t.swap(0, 1);
            }
            out.tets.push(t);
        }
        Ok(out)
    }

    /// Adds those of `flat`, all of whose corners were moved onto the skin, that
    /// fill a hole between the others.
    fn fill(&self, level: &impl Level, flat: &[[u32; 4]], inside: &mut Vec<[u32; 4]>) {
        if flat.is_empty() {
            return;
        }
        let side = |t: &[u32; 4], f: &[usize; 3]| {
            let mut n = f.map(|i| t[i]);
            n.sort_unstable();
            n
        };
        let mut sides: HashMap<[u32; 3], u32> = HashMap::default();
        for t in inside.iter() {
            for f in &TET_FACES {
                *sides.entry(side(t, f)).or_default() += 1;
            }
        }
        for t in flat {
            let open = |f: &[usize; 3]| sides.get(&side(t, f)) == Some(&1);
            if !TET_FACES.iter().all(open) || self.sine(t) < LEAST_SINE {
                continue;
            }
            let middle = t.map(|v| self.place(v)).into_iter().sum::<DVec3>() / 4.0;
            if level.sign(middle, 0.0) > 0 {
                inside.push(*t);
            }
        }
    }
}

/// A side of the mesh, its corners seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    pub nodes: [u32; 3],
    pub tet: u32,
    /// Its place in [`TET_FACES`].
    pub side: u8,
}

impl Tets {
    pub fn volume(&self) -> f64 {
        let of = |t: &[u32; 4]| {
            let [a, b, c, d] = t.map(|v| self.points[v as usize]);
            volume6(a, b, c, d) / 6.0
        };
        self.tets.iter().map(of).sum()
    }

    /// The sides that only one element has, in the order of the elements.
    pub fn skin(&self) -> Vec<Side> {
        let mut all: Vec<([u32; 3], Side)> = Vec::with_capacity(4 * self.tets.len());
        for (tet, t) in self.tets.iter().enumerate() {
            for (side, f) in TET_FACES.iter().enumerate() {
                let nodes = f.map(|i| t[i]);
                let mut key = nodes;
                key.sort_unstable();
                let own = Side {
                    nodes,
                    tet: tet as u32,
                    side: side as u8,
                };
                all.push((key, own));
            }
        }
        all.sort_unstable_by_key(|s| s.0);
        let once = all.chunk_by(|a, b| a.0 == b.0).filter(|c| c.len() == 1);
        let mut out: Vec<Side> = once.map(|c| c[0].1).collect();
        out.sort_unstable_by_key(|s| (s.tet, s.side));
        out
    }

    /// The elements at each corner.
    pub fn stars(&self) -> Vec<Vec<u32>> {
        let mut out = vec![Vec::new(); self.points.len()];
        for (e, t) in self.tets.iter().enumerate() {
            t.iter().for_each(|v| out[*v as usize].push(e as u32));
        }
        out
    }

    /// The edges, each once, the smaller corner first.
    pub fn edges(&self) -> Vec<(u32, u32)> {
        let of = |t: &[u32; 4]| TET_EDGES.map(|(a, b)| pair(t[a], t[b]));
        let mut out: Vec<Pair> = self.tets.iter().flat_map(of).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}
