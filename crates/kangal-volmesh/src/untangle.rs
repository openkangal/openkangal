// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parabolic elements folded by a curved face or edge, put right where they
//! are and nowhere else. Worst first, an element whose Jacobian ratio is low
//!
//! 1. lets its inside mid-side nodes give way: each searches for the place
//!    where the worst ratio of the elements around it is highest. The exact
//!    geometry stays;
//! 2. if it is still below the limit, pulls the one curved mid-side node that
//!    helps it most halfway back to the chord, straight at the fourth time,
//!    and looks at the elements around that node again.
//!
//! Each node is pulled at most [`PULLS`] times and an element with all nodes
//! on the chords has the ratio 1, so the work ends with every element valid.
//!
//! The ratio is the smallest anywhere in the element ([`scaled_jacobian`]): between
//! places looked at one by one an element can be folded, and the first integration
//! point in the fold would end the computation on the mesh.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::quality::scaled_jacobian;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Elements below this ratio lose accuracy: pulled back.
const LIMIT: f64 = 0.1;
/// Elements below this one let their inside nodes give way first.
const WEAK: f64 = 0.3;
/// Halvings of a node before it lies on the chord.
const PULLS: u8 = 4;

/// Outcome of [`untangle`].
pub(crate) struct Untangled {
    /// Smallest Jacobian ratio left.
    pub worst: f64,
    /// Nodes no longer on the exact geometry.
    pub pulled: Vec<u32>,
}

struct Curving<'a> {
    nodes: &'a mut [[f64; 3]],
    conn: &'a [u32],
    straight: &'a [DVec3],
    first_mid: usize,
    /// Elements around every mid-side node.
    around: Vec<Vec<u32>>,
}

impl Curving<'_> {
    fn element(&self, e: u32) -> &[u32] {
        &self.conn[e as usize * 10..(e as usize + 1) * 10]
    }

    fn at(&self, n: u32) -> DVec3 {
        DVec3::from(self.nodes[n as usize])
    }

    fn chord(&self, n: u32) -> DVec3 {
        self.straight[n as usize - self.first_mid]
    }

    /// Whether a mid-side node is off its chord; else the ratio is 1.
    fn curved(&self, e: u32) -> bool {
        self.element(e)[4..]
            .iter()
            .any(|&n| self.at(n) != self.chord(n))
    }

    fn ratio(&self, e: u32) -> f64 {
        let c = self.element(e);
        let mut x = [DVec3::ZERO; 10];
        for (x, &n) in x.iter_mut().zip(c) {
            *x = self.at(n);
        }
        scaled_jacobian(&x)
    }

    /// Worst ratio of the elements around `n`, given up below `floor`.
    fn worst_around(&self, n: u32, floor: f64) -> f64 {
        let mut worst = f64::INFINITY;
        for &e in &self.around[n as usize - self.first_mid] {
            worst = worst.min(self.ratio(e));
            if worst <= floor {
                break;
            }
        }
        worst
    }

    /// Pattern search of the inside mid-side node `n`.
    fn give_way(&mut self, n: u32, reach: f64) {
        let mut best = self.worst_around(n, f64::NEG_INFINITY);
        let mut step = 0.1 * reach;
        let mut rounds = 0;
        while step > 0.01 * reach && rounds < 16 {
            rounds += 1;
            let from = self.nodes[n as usize];
            let mut found = false;
            for d in [DVec3::X, DVec3::Y, DVec3::Z]
                .into_iter()
                .flat_map(|d| [d, -d])
            {
                self.nodes[n as usize] = (DVec3::from(from) + d * step).to_array();
                let q = self.worst_around(n, best);
                if q > best + 1e-3 {
                    best = q;
                    found = true;
                    break;
                }
                self.nodes[n as usize] = from;
            }
            if !found {
                step *= 0.5;
            }
        }
    }

    /// Element `e` with node `n` pulled halfway to the chord.
    fn ratio_pulled(&mut self, e: u32, n: u32) -> f64 {
        let from = self.nodes[n as usize];
        self.nodes[n as usize] = ((self.at(n) + self.chord(n)) * 0.5).to_array();
        let q = self.ratio(e);
        self.nodes[n as usize] = from;
        q
    }
}

/// Makes every Tet10 of `conn` valid by moving mid-side nodes (ids from
/// `first_mid`, chord midpoints `straight`). `free[i]` says that mid-side node
/// `i` is inside the part and may lie anywhere.
pub(crate) fn untangle(
    nodes: &mut [[f64; 3]],
    conn: &[u32],
    straight: &[DVec3],
    first_mid: usize,
    free: &[bool],
) -> Untangled {
    let ne = conn.len() / 10;
    let mut c = Curving {
        nodes,
        conn,
        straight,
        first_mid,
        around: Vec::new(),
    };
    let mut weak: Vec<(f64, u32)> = Vec::new();
    let mut worst = 1.0f64;
    for e in (0..ne as u32).filter(|&e| c.curved(e)) {
        let q = c.ratio(e);
        worst = worst.min(q);
        if q < WEAK {
            weak.push((q, e));
        }
    }
    if weak.is_empty() {
        let pulled = Vec::new();
        return Untangled { worst, pulled };
    }
    weak.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    c.around = vec![Vec::new(); straight.len()];
    for e in 0..ne as u32 {
        for i in 4..10 {
            let n = c.element(e)[i] as usize;
            c.around[n - first_mid].push(e);
        }
    }
    let size = |c: &Curving, e: u32| {
        let x = c.element(e);
        (c.at(x[0]).distance(c.at(x[1])) + c.at(x[2]).distance(c.at(x[3]))) * 0.5
    };
    for &(_, e) in &weak {
        for i in 4..10 {
            let n = c.element(e)[i];
            if free[n as usize - first_mid] {
                let reach = size(&c, e);
                c.give_way(n, reach);
            }
        }
    }
    let mut pulls: BTreeMap<u32, u8> = BTreeMap::new();
    // Every element, not only the weak ones: a node that gives way for a
    // folded element may take from a good one beside it.
    let mut todo: BTreeSet<u32> = (0..ne as u32)
        .filter(|&e| c.curved(e) && c.ratio(e) < LIMIT)
        .collect();
    while let Some(e) = todo.pop_first() {
        while c.ratio(e) < LIMIT {
            // The node whose pull helps this element most.
            let mut pick: Option<(f64, u32)> = None;
            for i in 4..10 {
                let n = c.element(e)[i];
                if c.at(n) != c.chord(n) {
                    let q = c.ratio_pulled(e, n);
                    if pick.is_none_or(|p| q > p.0) {
                        pick = Some((q, n));
                    }
                }
            }
            let Some((_, n)) = pick else {
                break;
            };
            let count = pulls.entry(n).or_insert(0);
            *count += 1;
            let q = if *count >= PULLS {
                c.chord(n)
            } else {
                (c.at(n) + c.chord(n)) * 0.5
            };
            c.nodes[n as usize] = q.to_array();
            todo.extend(
                c.around[n as usize - first_mid]
                    .iter()
                    .copied()
                    .filter(|&o| o != e),
            );
        }
    }
    let worst = (0..ne as u32)
        .filter(|&e| c.curved(e))
        .map(|e| c.ratio(e))
        .fold(1.0, f64::min);
    let pulled = pulls
        .into_keys()
        .filter(|&n| !free[n as usize - first_mid])
        .collect();
    Untangled { worst, pulled }
}

#[cfg(test)]
#[path = "untangle_tests.rs"]
mod tests;
