// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a scanned mesh has too much of: loose pieces are left out
//! (docs/design/voxel-grid.md, *From a mesh*).

use crate::triangle_tree::area_normal;
use glam::DVec3;
use std::collections::BTreeMap;

/// The triangles that have an area and corners in the list.
pub(super) fn sound(points: &[DVec3], triangles: &[[u32; 3]]) -> Vec<[u32; 3]> {
    let good = |t: &&[u32; 3]| {
        t.iter()
            .all(|&i| points.get(i as usize).is_some_and(|p| p.is_finite()))
            && t[0] != t[1]
            && t[1] != t[2]
            && t[2] != t[0]
    };
    triangles.iter().filter(good).copied().collect()
}

/// Leaves out the pieces with less than `least` (0 to 1) of the area of the
/// largest. Returns how many went.
pub(super) fn drop_pieces(points: &[DVec3], triangles: &mut Vec<[u32; 3]>, least: f64) -> usize {
    let mut root: Vec<u32> = (0..points.len() as u32).collect();
    fn find(root: &mut [u32], mut i: u32) -> u32 {
        while root[i as usize] != i {
            root[i as usize] = root[root[i as usize] as usize];
            i = root[i as usize];
        }
        i
    }
    for t in triangles.iter() {
        for k in 1..3 {
            let (a, b) = (find(&mut root, t[0]), find(&mut root, t[k]));
            root[a.max(b) as usize] = a.min(b);
        }
    }
    let mut area: BTreeMap<u32, f64> = BTreeMap::new();
    for t in triangles.iter() {
        let size = area_normal(&t.map(|i| points[i as usize])).length();
        *area.entry(find(&mut root, t[0])).or_default() += size;
    }
    let most = area.values().fold(0.0, |a: f64, b| a.max(*b));
    let gone = area.values().filter(|a| **a < least * most).count();
    if gone > 0 {
        triangles.retain(|t| area[&find(&mut root, t[0])] >= least * most);
    }
    gone
}
