// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether what a file says of a mesh can be true, without looking at every
//! edge with its neighbours as [`MeshBody::topology`] does.

use crate::body::{MeshBody, Topology};
use crate::clean::f32_key;

/// Spreads the bits of `x`.
fn mix(x: u64) -> u64 {
    let x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

impl MeshBody {
    /// Whether `told` can be the topology of this mesh, as it is or as it is
    /// written ([`MeshBody::written`]). The counts are held against the mesh;
    /// of one said to be closed each edge must be there as often one way as
    /// the other. That is asked by a sum over the edges, which is 0 then and
    /// practically never else: some additions for each triangle, no list.
    pub fn may_have(&self, told: &Topology) -> bool {
        let edges = 3 * self.triangles.len();
        let few = [
            told.boundary_edges,
            told.non_manifold_edges,
            told.misoriented_edges,
            told.non_manifold_vertices,
        ];
        if told.triangles != self.triangles.len()
            || told.vertices > self.positions.len()
            || told.degenerate > told.triangles
            || few.iter().any(|n| *n > edges)
        {
            return false;
        }
        !told.is_watertight() || self.is_balanced()
    }

    fn is_balanced(&self) -> bool {
        // Corners that are written alike count as one.
        let own = |p| {
            let [x, y, z] = f32_key(p).map(u64::from);
            mix(mix(((x << 32) | y).wrapping_add(0x9e37_79b9_7f4a_7c15)) ^ z)
        };
        let points: Vec<u64> = self.positions.iter().map(|p| own(*p)).collect();
        let way = |a: u64, b: u64| mix(a.wrapping_mul(3) ^ b);
        let mut sum = 0_u64;
        for t in &self.triangles {
            for k in 0..3 {
                let ends = [t[k], t[(k + 1) % 3]].map(|v| points.get(v as usize));
                let [Some(&a), Some(&b)] = ends else {
                    return false;
                };
                sum = sum.wrapping_add(way(a, b)).wrapping_sub(way(b, a));
            }
        }
        sum == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    /// A tetrahedron, its corners given apart for each triangle when `apart`.
    fn tetrahedron(apart: bool) -> MeshBody {
        let p = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
        let t = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]];
        if !apart {
            return MeshBody {
                positions: p.to_vec(),
                triangles: t.to_vec(),
            };
        }
        MeshBody {
            positions: t.iter().flatten().map(|v| p[*v as usize]).collect(),
            triangles: (0..4).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect(),
        }
    }

    #[test]
    fn what_is_true_of_a_mesh_may_be_told() {
        for apart in [false, true] {
            let m = tetrahedron(apart);
            let written = m.written().topology();
            assert!(written.is_manifold());
            assert!(m.may_have(&written) && m.may_have(&m.topology()));
            let mut open = m.clone();
            open.triangles.pop();
            assert!(open.may_have(&open.written().topology()));
        }
        assert!(MeshBody::default().may_have(&Topology::default()));
    }

    #[test]
    fn a_hole_or_a_flip_is_not_told_away() {
        let m = tetrahedron(false);
        let closed = m.topology();
        let mut open = m.clone();
        open.triangles.pop();
        assert!(!open.may_have(&closed), "a triangle less");
        let told = Topology {
            triangles: 3,
            ..closed
        };
        assert!(
            !open.may_have(&told),
            "the count is right, the hole is there"
        );
        let mut flipped = m.clone();
        flipped.triangles[0].swap(0, 1);
        assert!(!flipped.may_have(&closed));
        let many = Topology {
            boundary_edges: 1000,
            ..closed
        };
        assert!(!m.may_have(&many));
    }
}
