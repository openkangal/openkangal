// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skins of the bodies as a picture takes them, and values of the
//! elements brought to their nodes.

use super::space::Space;
use crate::structure::BodyRange;
use glam::DVec3;
use kangal_volmesh::space::SkinTriangle;

/// The skins one after the other, each with nodes of its own; the triangles
/// of a face stand together.
#[derive(Default)]
pub(crate) struct Skins {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face of its body each triangle lies on.
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    /// Of each node its number in the mesh and the region of its body.
    pub of: Vec<(usize, usize)>,
}

impl Skins {
    pub(super) fn of(space: &Space) -> Skins {
        Skins::laid(&space.mesh.nodes, &space.skins)
    }

    /// `skins`: of each body, on the nodes `places` of a mesh.
    pub fn laid(places: &[[f64; 3]], skins: &[Vec<SkinTriangle>]) -> Skins {
        let mut out = Skins::default();
        for (b, skin) in skins.iter().enumerate() {
            out.add(b + 1, skin, places);
        }
        out
    }

    fn add(&mut self, region: usize, skin: &[SkinTriangle], places: &[[f64; 3]]) {
        let (first, first_triangle) = (self.nodes.len(), self.triangles.len());
        let mut own = vec![u32::MAX; places.len()];
        let mut sorted: Vec<&SkinTriangle> = skin.iter().collect();
        sorted.sort_by_key(|t| t.face);
        for t in sorted {
            for v in t.nodes.map(|v| v as usize) {
                if own[v] == u32::MAX {
                    own[v] = self.nodes.len() as u32;
                    self.nodes.push(places[v].into());
                    self.of.push((v, region));
                }
            }
            self.triangles.push(t.nodes.map(|v| own[v as usize]));
            self.faces.push(t.face as u32);
        }
        self.bodies.push(BodyRange {
            nodes: first..self.nodes.len(),
            skin: first_triangle..self.triangles.len(),
        });
    }
}

/// A field at the nodes of the mesh, seen from one region: the mean of its
/// elements around a node by their volume.
pub(super) struct Means {
    sum: Vec<DVec3>,
    volume: Vec<f64>,
}

impl Means {
    /// `at`: the field at corner `k` of an element.
    pub fn of(space: &Space, region: u32, at: impl Fn(usize, usize) -> [f64; 3]) -> Means {
        let count = space.mesh.nodes.len();
        let mut out = Means {
            sum: vec![DVec3::ZERO; count],
            volume: vec![0.0; count],
        };
        let own = (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] == region);
        for t in own {
            let volume = space.mesh.volume(t);
            for (k, v) in space.mesh.tets[t].iter().enumerate() {
                out.sum[*v as usize] += volume * DVec3::from(at(t, k));
                out.volume[*v as usize] += volume;
            }
        }
        out
    }

    /// `None` where the region does not reach.
    pub fn at(&self, node: usize) -> Option<DVec3> {
        let v = self.volume[node];
        (v > 0.0).then(|| self.sum[node] / v)
    }
}
