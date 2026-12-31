// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where two joined faces meet, seen from both sides: the nodes with their
//! normals and their part of the common area, and the pressure that belongs
//! to the forces on them. Design: `docs/design/mesh-connections.md`.

use super::surface::Patch;
use super::tie::Meeting;
use super::vec3::{dot, V3};
use super::weights::BLEND;
use crate::face_shape::face_corners;
use std::collections::{BTreeMap, BTreeSet};

/// Unit normals out of a body at some of its nodes, by their number in the
/// mesh of the body.
pub type NodeNormals = BTreeMap<u32, V3>;

/// Nodes with less than this part of the largest share have hardly any
/// common area; their forces say nothing about the pressure.
const LEAST_SHARE: f64 = 0.02;

/// A node of one side.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SideNode {
    /// Out of its body.
    pub normal: V3,
    /// Its part of the common area.
    pub share: f64,
}

/// One of the two joined faces.
#[derive(Clone, Debug, Default)]
pub(crate) struct Side {
    /// By node number over all bodies.
    pub nodes: BTreeMap<usize, SideNode>,
    /// The mid nodes with the two ends of their edges.
    mids: BTreeMap<usize, [usize; 2]>,
}

/// Two joined faces; the first and the second of the joint.
#[derive(Clone, Debug)]
pub(crate) struct Interface {
    pub sides: [Side; 2],
    /// The centre of the common area.
    pub centre: V3,
}

impl Interface {
    /// Also says whether the following face has a sharp edge inside. The
    /// first nodes of the two bodies have the numbers `offsets`.
    pub fn of(met: &Meeting, normals: &[NodeNormals; 2], offsets: [usize; 2]) -> (Interface, bool) {
        let [own, other] = met.common.shares(met.follower, met.leader);
        let (at, across) = if met.first_follows { (0, 1) } else { (1, 0) };
        let (follower, sharp) = Side::of(met.follower, &own, &normals[at], offsets[at]);
        let (leader, _) = Side::of(met.leader, &other, &normals[across], offsets[across]);
        let sides = if met.first_follows {
            [follower, leader]
        } else {
            [leader, follower]
        };
        let centre = met.common.centre();
        (Interface { sides, centre }, sharp)
    }
}

impl Side {
    fn of(
        patch: &Patch,
        shares: &BTreeMap<usize, f64>,
        known: &NodeNormals,
        offset: usize,
    ) -> (Side, bool) {
        let (normals, sharp) = patch.normals();
        let node = |(n, mean): (usize, V3)| {
            let exact = u32::try_from(n - offset).ok().and_then(|n| known.get(&n));
            let normal = *exact.unwrap_or(&mean);
            let share = shares.get(&n).copied().unwrap_or(0.0);
            (n, SideNode { normal, share })
        };
        let mut mids = BTreeMap::new();
        for face in &patch.faces {
            let nodes = face.nodes();
            let corners = face_corners(nodes.len());
            for (k, middle) in nodes[corners..].iter().enumerate() {
                mids.insert(*middle, [nodes[k], nodes[(k + 1) % corners]]);
            }
        }
        let nodes = normals.into_iter().map(node).collect();
        (Side { nodes, mids }, sharp)
    }

    /// The numbers of the nodes.
    pub fn numbers(&self) -> BTreeSet<usize> {
        self.nodes.keys().copied().collect()
    }

    /// The pressure at each node that goes with the `forces` on them; zero
    /// where they pull. The force of a middle node of a face belongs in
    /// part to the ends of its edge: alone, the corners would have none.
    pub fn pressure(&self, forces: &BTreeMap<usize, V3>) -> BTreeMap<usize, f64> {
        let press = |n: usize| {
            let node = &self.nodes[&n];
            forces.get(&n).map_or(0.0, |f| -dot(*f, node.normal))
        };
        let mut sums: BTreeMap<usize, f64> = BTreeMap::new();
        for &n in self.nodes.keys() {
            let own = press(n);
            match self.mids.get(&n) {
                Some(ends) => {
                    *sums.entry(n).or_insert(0.0) += (1.0 - 2.0 * BLEND) * own;
                    for end in ends {
                        *sums.entry(*end).or_insert(0.0) += BLEND * own;
                    }
                }
                None => *sums.entry(n).or_insert(0.0) += own,
            }
        }
        let largest = self.nodes.values().map(|n| n.share).fold(0.0, f64::max);
        sums.retain(|n, _| self.nodes[n].share > LEAST_SHARE * largest);
        for (n, p) in &mut sums {
            *p = (*p / self.nodes[n].share).max(0.0);
        }
        sums
    }

    /// The value at each node of a pressure given by its amounts of the
    /// positive functions of the nodes.
    pub fn values_of(&self, amounts: &BTreeMap<usize, f64>) -> BTreeMap<usize, f64> {
        let amount = |n: usize| amounts.get(&n).copied().unwrap_or(0.0);
        let value = |&n: &usize| match self.mids.get(&n) {
            Some([a, b]) => BLEND * (amount(*a) + amount(*b)) + (1.0 - 2.0 * BLEND) * amount(n),
            None => amount(n),
        };
        self.nodes.keys().map(|n| (*n, value(n))).collect()
    }
}
