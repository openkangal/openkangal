// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nodes of a face that a joint holds on to, as one: their mean place and
//! the turning that fits them best, however far they went. For small motions
//! it is the spreading link of the linear case. Design:
//! `docs/design/nonlinear.md`, "Joints that turn".

use super::super::tensor::{det, eigen, inverse, product, transposed, M3, UNIT};
use super::spin::{skew, times};
use crate::coupling::vec3::{add_scaled, cross, dot, norm, sub, V3};
use crate::coupling::Linked;

/// A node: its first freedom, its share (all together 1) and its place from
/// the middle of all.
struct Held {
    freedom: usize,
    share: f64,
    arm: V3,
}

pub(super) struct Grip {
    nodes: Vec<Held>,
    pub centre: V3,
    /// `Σ share arm armᵀ`.
    moments: M3,
}

/// Where a grip is.
pub(super) struct Stand {
    pub centre: V3,
    pub turn: M3,
    /// The arms, turned but not strained.
    arms: Vec<V3>,
    /// `Σ share turned-arm present-armᵀ`: symmetric.
    spread: M3,
    /// Makes the turning from `Σ share arm × motion`.
    back: M3,
}

fn outer(to: &mut M3, a: V3, b: V3, by: f64) {
    for (row, a) in to.iter_mut().zip(a) {
        row.iter_mut().zip(b).for_each(|(o, b)| *o += by * a * b);
    }
}

fn trace(m: &M3) -> f64 {
    m[0][0] + m[1][1] + m[2][2]
}

/// What the nodes set against turning.
fn resists(spread: &M3) -> M3 {
    let whole = trace(spread);
    std::array::from_fn(|i| std::array::from_fn(|j| whole * UNIT[i][j] - spread[i][j]))
}

impl Grip {
    /// `None` for nodes that do not say how they turn.
    pub fn new(nodes: &[Linked]) -> Option<Grip> {
        let whole: f64 = nodes.iter().map(|n| n.2).sum();
        if !(whole > 0.0 && whole.is_finite()) {
            return None;
        }
        let mut centre = [0.0; 3];
        for n in nodes {
            centre = add_scaled(centre, n.2 / whole, n.1);
        }
        let own = nodes.iter().filter(|n| n.2 != 0.0);
        let nodes: Vec<Held> = own
            .map(|&(node, place, share)| Held {
                freedom: 3 * node,
                share: share / whole,
                arm: sub(place, centre),
            })
            .collect();
        let mut moments = [[0.0; 3]; 3];
        for n in &nodes {
            outer(&mut moments, n.arm, n.arm, n.share);
        }
        let out = Grip {
            nodes,
            centre,
            moments,
        };
        // As the spreading link: not all on a line.
        let inertia = resists(&out.moments);
        (det(&inertia) > 1e-9 * trace(&inertia).powi(3)).then_some(out)
    }

    /// The mean distance of the nodes from their middle.
    pub fn size(&self) -> f64 {
        trace(&self.moments).abs().sqrt()
    }

    pub fn freedoms(&self) -> impl Iterator<Item = u32> + '_ {
        (self.nodes.iter()).flat_map(|n| (0..3).map(move |k| (n.freedom + k) as u32))
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Where the grip is at the displacements `u`.
    pub fn stand(&self, u: &[f64]) -> Stand {
        let moved = |n: &Held| -> V3 { [u[n.freedom], u[n.freedom + 1], u[n.freedom + 2]] };
        let mut mean = [0.0; 3];
        for n in &self.nodes {
            mean = add_scaled(mean, n.share, moved(n));
        }
        // How the arms changed, as a matrix; its turning is what is asked.
        let mut change = [[0.0; 3]; 3];
        for n in &self.nodes {
            let now = add_scaled(sub(moved(n), mean), 1.0, n.arm);
            outer(&mut change, now, n.arm, n.share);
        }
        let turn = self.turning(&change);
        let spread = product(&turn, &transposed(&change));
        let inertia = resists(&spread);
        Stand {
            centre: add_scaled(self.centre, 1.0, mean),
            arms: self.nodes.iter().map(|n| times(&turn, n.arm)).collect(),
            back: inverse(&inertia, det(&inertia)),
            turn,
            spread,
        }
    }

    /// The turning in `change`: that part of it which leaves the rest
    /// symmetric. The nodes of a flat face give nothing across it, so the
    /// third axis comes from the other two.
    fn turning(&self, change: &M3) -> M3 {
        let (_, q) = eigen(&product(&transposed(change), change));
        let axis = |k: usize| -> V3 { [q[0][k], q[1][k], q[2][k]] };
        let mut order = [0, 1, 2].map(|k| {
            let now = times(change, axis(k));
            (norm(now), now, axis(k))
        });
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let [first, second, _] = order.map(|(size, now, was)| {
            // The shares of a part of a face can be below zero.
            let sign = dot(was, times(&self.moments, was)).signum();
            (now.map(|x| sign * x / size), was)
        });
        let third = (cross(first.0, second.0), cross(first.1, second.1));
        let mut out = [[0.0; 3]; 3];
        for (now, was) in [first, second, third] {
            outer(&mut out, now, was, 1.0);
        }
        out
    }

    /// Spreads a force at the middle and a moment about it.
    pub fn take(&self, at: &Stand, [push, twist]: [V3; 2], out: &mut [f64]) {
        let own = self.spread(at, [push, twist]);
        for (n, own) in self.nodes.iter().zip(own.chunks_exact(3)) {
            for (k, f) in own.iter().enumerate() {
                out[n.freedom + k] += f;
            }
        }
    }

    /// The same on the freedoms of its nodes alone, one after the other.
    pub fn spread(&self, at: &Stand, [push, twist]: [V3; 2]) -> Vec<f64> {
        let spin = times(&at.back, twist);
        let nodes = self.nodes.iter().zip(&at.arms);
        nodes
            .flat_map(|(n, arm)| {
                let own = add_scaled(push, 1.0, cross(spin, *arm));
                own.map(|f| n.share * f)
            })
            .collect()
    }

    /// How the middle moves (three rows) and the grip turns (three more) with
    /// each freedom of its nodes.
    pub fn slopes(&self, at: &Stand) -> [Vec<f64>; 6] {
        let mut out: [Vec<f64>; 6] = std::array::from_fn(|_| vec![0.0; 3 * self.len()]);
        for (i, (n, arm)) in self.nodes.iter().zip(&at.arms).enumerate() {
            let turns = product(&at.back, &skew(*arm));
            for k in 0..3 {
                out[k][3 * i + k] = n.share;
                for (row, own) in out[3..].iter_mut().zip(turns) {
                    row[3 * i + k] = n.share * own[k];
                }
            }
        }
        out
    }

    /// Takes off `out` (the freedoms of the nodes, `size` in a row, from
    /// `first` on) how the forces of the moment `twist` change with the
    /// nodes while the moment stays.
    pub fn bend(&self, at: &Stand, twist: V3, (out, size, first): (&mut [f64], usize, usize)) {
        let spin = times(&at.back, twist);
        let through = times(&at.spread, spin);
        for (j, (n, arm)) in self.nodes.iter().zip(&at.arms).enumerate() {
            for k in 0..3 {
                let mut way = [0.0; 3];
                way[k] = n.share;
                let turn = times(&at.back, cross(*arm, way));
                // What the change of the spread does to the spin.
                let mut change = cross(turn, through);
                change = add_scaled(change, dot(way, spin), *arm);
                change = add_scaled(change, -dot(*arm, way), spin);
                let more = times(&at.back, change);
                for (i, (m, own)) in self.nodes.iter().zip(&at.arms).enumerate() {
                    let force = add_scaled(cross(more, *own), 1.0, cross(spin, cross(turn, *own)));
                    for (r, f) in force.iter().enumerate() {
                        out[(first + 3 * i + r) * size + first + 3 * j + k] -= m.share * f;
                    }
                }
            }
        }
    }
}
