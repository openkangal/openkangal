// SPDX-License-Identifier: AGPL-3.0-or-later
//! A region of no known shape (docs/design/mesh-fit.md, *Patch*): all that hangs
//! together with the clicks over no edge.

use super::Skin;
use glam::DVec3;
use std::collections::{BTreeMap, VecDeque};

/// How far a free region goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The most a facet turns from the one beside it, radians.
    pub edge: f64,
    /// The most a facet turns from the middle direction of the clicks, radians.
    pub turn: f64,
    /// The farthest from a click, mm; 0: no limit.
    pub distance: f64,
}

/// The triangles that belong to the free region around `seeds`, sorted.
pub fn smooth_region(skin: &Skin, seeds: &[u32], reach: Reach) -> Vec<u32> {
    let mut own: Vec<u32> = seeds.to_vec();
    own.retain(|s| (*s as usize) < skin.triangles());
    own.sort_unstable();
    own.dedup();
    let sum: DVec3 = own.iter().map(|s| skin.normals[*s as usize]).sum();
    let Some(middle) = sum.try_normalize() else {
        return Vec::new();
    };
    let places: Vec<DVec3> = own.iter().map(|s| skin.middles[*s as usize]).collect();
    let is_near =
        |p: DVec3| reach.distance <= 0.0 || places.iter().any(|s| s.distance(p) <= reach.distance);
    let (edge, turn) = (reach.edge.cos(), reach.turn.cos());
    let mut taken = vec![false; skin.triangles()];
    for s in &own {
        taken[*s as usize] = true;
    }
    let mut next: VecDeque<u32> = own.iter().copied().collect();
    while let Some(t) = next.pop_front() {
        let normal = skin.normals[t as usize];
        for other in skin.around(t) {
            let k = other as usize;
            if taken[k] || skin.normals[k].dot(normal) < edge || skin.normals[k].dot(middle) < turn
            {
                continue;
            }
            if is_near(skin.middles[k]) {
                taken[k] = true;
                next.push_back(other);
            }
        }
    }
    (0..skin.triangles() as u32)
        .filter(|t| taken[*t as usize])
        .collect()
}

/// The points of `region`, each with the direction the surface looks there.
pub fn region_points(skin: &Skin, region: &[u32]) -> (Vec<DVec3>, Vec<DVec3>) {
    let mut at: BTreeMap<u32, DVec3> = BTreeMap::new();
    for t in region {
        let k = *t as usize;
        for p in skin.triangles[k] {
            *at.entry(p).or_default() += skin.areas[k] * skin.normals[k];
        }
    }
    at.into_iter()
        .filter_map(|(p, n)| Some((skin.points[p as usize], n.try_normalize()?)))
        .unzip()
}
