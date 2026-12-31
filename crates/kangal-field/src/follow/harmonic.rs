// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moves inside by Laplace's equation on the mesh as it was: each corner goes by a mean of
//! its neighbours. It takes no large table, but nothing in it keeps an element from
//! turning over, and it is weak at inner corners: for small changes of large meshes.

use super::FollowFault;
use crate::solid::{stiffness_rule, Solid};
use crate::vec3::{add, dot, sub, V3};
use crate::Mesh;

/// What may be left of the equations, over their right side.
const LEFT: f64 = 1e-10;
const ROUNDS: usize = 5000;
const NONE: u32 = u32::MAX;

/// The moves of the corners `inside`, with those of the outside from `given`.
pub(super) fn moves(
    mesh: &Mesh,
    given: &[Option<V3>],
    inside: &[usize],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<V3>, FollowFault> {
    let mut row_of = vec![NONE; mesh.nodes.len()];
    for (row, n) in inside.iter().enumerate() {
        row_of[*n] = row as u32;
    }
    let mut entries: Vec<(u32, u32, f64)> = Vec::new();
    let mut right = vec![[0.0; 3]; inside.len()];
    for (e, ty, own) in mesh.elements() {
        if e % 1024 == 0 && stopped() {
            return Err(FollowFault::Stopped);
        }
        let count = ty.corner_count();
        let corners = &own[..count];
        if corners.iter().all(|n| row_of[*n as usize] == NONE) {
            continue;
        }
        let solid = Solid::of(mesh, ty, own).linear();
        for (p, w) in stiffness_rule(ty.linear()) {
            let at = solid.at(p).ok_or(FollowFault::Flat(e))?;
            for (a, ga) in corners.iter().zip(&at.gradient) {
                let row = row_of[*a as usize];
                if row == NONE {
                    continue;
                }
                for (b, gb) in corners.iter().zip(&at.gradient) {
                    let value = w * at.det * dot(*ga, *gb);
                    let b = *b as usize;
                    match (row_of[b], given[b]) {
                        (NONE, Some(new)) => {
                            let way = sub(new, mesh.nodes[b]);
                            add(&mut right[row as usize], -value, way);
                        }
                        (NONE, None) => {}
                        (column, _) => entries.push((row, column, value)),
                    }
                }
            }
        }
    }
    let table = Table::of(entries, inside.len());
    let mut out = vec![[0.0; 3]; inside.len()];
    for d in 0..3 {
        let right: Vec<f64> = right.iter().map(|r| r[d]).collect();
        let own = table.solve(&right, stopped)?;
        for (o, x) in out.iter_mut().zip(own) {
            o[d] = x;
        }
    }
    Ok(out)
}

/// The equations by rows.
struct Table {
    /// Where each row begins, and the end of the last.
    first: Vec<usize>,
    entries: Vec<(u32, f64)>,
    diagonal: Vec<f64>,
}

impl Table {
    fn of(mut all: Vec<(u32, u32, f64)>, rows: usize) -> Table {
        all.sort_unstable_by_key(|(row, column, _)| (*row, *column));
        let mut out = Table {
            first: vec![0; rows + 1],
            entries: Vec::new(),
            diagonal: vec![0.0; rows],
        };
        let mut last = None;
        for (row, column, value) in all {
            if last == Some((row, column)) {
                if let Some(own) = out.entries.last_mut() {
                    own.1 += value;
                }
            } else {
                out.entries.push((column, value));
                out.first[row as usize + 1] = out.entries.len();
                last = Some((row, column));
            }
            if row == column {
                out.diagonal[row as usize] += value;
            }
        }
        // A row with nothing in it begins and ends where the one before ends.
        for i in 1..out.first.len() {
            out.first[i] = out.first[i].max(out.first[i - 1]);
        }
        out
    }

    fn times(&self, x: &[f64]) -> Vec<f64> {
        let row = |i: usize| {
            let own = &self.entries[self.first[i]..self.first[i + 1]];
            own.iter().map(|(k, v)| v * x[*k as usize]).sum()
        };
        (0..x.len()).map(row).collect()
    }

    /// Conjugate gradients, each equation over its diagonal.
    fn solve(&self, right: &[f64], stopped: &dyn Fn() -> bool) -> Result<Vec<f64>, FollowFault> {
        let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let over = |r: &[f64]| -> Vec<f64> {
            let own = r.iter().zip(&self.diagonal);
            own.map(|(r, d)| if *d > 0.0 { r / d } else { 0.0 })
                .collect()
        };
        let mut x = vec![0.0; right.len()];
        let size = product(right, right).sqrt();
        if size == 0.0 {
            return Ok(x);
        }
        let mut rest = right.to_vec();
        let mut z = over(&rest);
        let mut way = z.clone();
        let mut energy = product(&rest, &z);
        for _ in 0..ROUNDS {
            if stopped() {
                return Err(FollowFault::Stopped);
            }
            let pull = self.times(&way);
            let step = energy / product(&way, &pull);
            x.iter_mut().zip(&way).for_each(|(x, w)| *x += step * w);
            (rest.iter_mut().zip(&pull)).for_each(|(r, p)| *r -= step * p);
            let left = product(&rest, &rest).sqrt() / size;
            if left <= LEFT {
                return Ok(x);
            }
            if !left.is_finite() {
                break;
            }
            z = over(&rest);
            let next = product(&rest, &z);
            let part = next / energy;
            energy = next;
            for (w, z) in way.iter_mut().zip(&z) {
                *w = z + part * *w;
            }
        }
        Err(FollowFault::Unsettled)
    }
}
