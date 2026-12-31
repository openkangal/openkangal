// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nodes of a mesh without its elements: which are near a point, and how
//! much each counts for a value there.

use glam::{DMat3, DVec3};
use kangal_geom::bvh::Bvh;
use std::collections::BTreeMap;

/// Nodes a value is read from; more where those lie flat, as in the layers of
/// flat elements below a skin.
const AROUND: usize = 16;
const MOST: usize = 256;
/// The spread of nodes that say how a value changes in every direction: the
/// product of the three over the cube of their sum.
const FLAT: f64 = 1e-6;
/// The same once the nearest nodes count most.
const WEIGHED: f64 = 1e-10;

pub(super) struct Cloud<'a> {
    nodes: &'a [DVec3],
    /// Those of them that are looked at.
    own: Vec<u32>,
    tree: Bvh,
    size: f64,
}

impl<'a> Cloud<'a> {
    pub fn new(nodes: &'a [DVec3], own: Vec<u32>) -> Cloud<'a> {
        let at = |i: &u32| (nodes[*i as usize], nodes[*i as usize]);
        let boxes: Vec<(DVec3, DVec3)> = own.iter().map(at).collect();
        let (lo, hi) = (nodes.iter()).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
        Cloud {
            nodes,
            own,
            tree: Bvh::new(&boxes),
            size: (hi - lo).length(),
        }
    }

    /// The nodes no further than `reach` from `p`, the nearest first, with
    /// their distances.
    pub fn within(&self, p: DVec3, reach: f64) -> Vec<(f64, u32)> {
        let grown = DVec3::splat(reach);
        let found = self.tree.overlapping(p - grown, p + grown).into_iter();
        let mut out: Vec<_> = found
            .map(|i| (self.nodes[self.own[i] as usize].distance(p), self.own[i]))
            .filter(|n| n.0 <= reach)
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// The `count` nearest nodes, fewer when there are no more; looked for in
    /// a ball that grows from `start`.
    pub fn near(&self, p: DVec3, count: usize, start: f64) -> Vec<(f64, u32)> {
        let mut reach = start.max(1e-6 * self.size);
        loop {
            let mut out = self.within(p, reach);
            if out.len() >= count.min(self.own.len()) {
                out.truncate(count);
                return out;
            }
            reach *= 2.0;
        }
    }

    fn is_flat(&self, near: &[(f64, u32)]) -> bool {
        let at = |n: &(f64, u32)| self.nodes[n.1 as usize];
        let middle = near.iter().map(at).sum::<DVec3>() / near.len() as f64;
        let spread = near.iter().fold(DMat3::ZERO, |m, n| {
            let away = at(n) - middle;
            m + DMat3::from_cols(away * away.x, away * away.y, away * away.z)
        });
        let sum = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
        spread.determinant() <= FLAT * sum.powi(3)
    }

    /// Adds `times` the weights of the nodes for the value at `p`: a straight
    /// course fitted to those around it, the nearest ones counting most.
    pub fn read(&self, p: DVec3, start: f64, times: f64, out: &mut BTreeMap<u32, f64>) {
        let mut count = AROUND;
        let near = loop {
            let near = self.near(p, count, start);
            if near.len() < count || count >= MOST || !self.is_flat(&near) {
                break near;
            }
            count *= 2;
        };
        let far = near.last().map_or(1.0, |n| n.0).max(1e-300);
        let one = |&(distance, i): &(f64, u32)| {
            let away = (self.nodes[i as usize] - p) / far;
            let weight = 1.0 / ((distance / far).powi(2) + 1e-6);
            (i, weight, away)
        };
        let rows: Vec<(u32, f64, DVec3)> = near.iter().map(one).collect();
        let sum: f64 = rows.iter().map(|r| r.1).sum();
        // From their middle, else a node close to `p`, which counts far more
        // than the rest, would hide how the others lie.
        let middle = rows.iter().map(|r| r.2 * (r.1 / sum)).sum::<DVec3>();
        let spread = rows.iter().fold(DMat3::ZERO, |m, (_, w, r)| {
            let away = *r - middle;
            m + DMat3::from_cols(away * away.x, away * away.y, away * away.z) * (w / sum)
        });
        // All of them in one plane give no slope across it.
        let size = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
        let slope = match spread.determinant() > WEIGHED * size.powi(3) {
            true => spread.inverse() * -middle,
            false => DVec3::ZERO,
        };
        for (i, weight, r) in rows {
            let own = 1.0 + slope.dot(r - middle);
            *out.entry(i).or_default() += times * weight / sum * own;
        }
    }
}
