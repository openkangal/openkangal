// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh feature `Mesh.n`: an imported triangle mesh (STL), kept in the part
//! file in its own unit. It is shown, picked as a whole, measured (area always;
//! volume and centre of gravity when it is closed), part of a clash and of an
//! export; nothing is modelled on it.

use super::LengthUnit;
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Triangles over shared vertices, counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshData {
    pub vertices: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// A Mesh.n feature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshBody {
    /// The unit of the stored coordinates: chosen on import, changed by
    /// editing the feature.
    #[serde(default)]
    pub unit: LengthUnit,
    /// The name of the file it came from, for the tree's tooltip.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Shared by the undo steps: copied only when changed (shared.rs).
    pub mesh: crate::shared::Shared<MeshData>,
}

/// What a mesh is measured by. `volume` and `centroid` only for a closed
/// mesh (they mean nothing for an open one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshProperties {
    pub area: f64,
    pub volume: Option<f64>,
    pub centroid: Option<DVec3>,
}

impl MeshData {
    /// The corners of triangle `t`.
    pub fn corners(&self, t: &[u32; 3]) -> Option<[DVec3; 3]> {
        Some([
            *self.vertices.get(t[0] as usize)?,
            *self.vertices.get(t[1] as usize)?,
            *self.vertices.get(t[2] as usize)?,
        ])
    }

    /// Is it closed: every edge of a triangle used by exactly one other
    /// triangle, the other way round (a watertight, consistently oriented
    /// mesh)?
    pub fn is_closed(&self) -> bool {
        if self.triangles.is_empty() {
            return false;
        }
        let mut uses: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &self.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a == b {
                    return false;
                }
                let (key, s) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let e = uses.entry(key).or_insert(0);
                // Uses along the key count 1, against it 256.
                *e += if s > 0 { 1 } else { 1 << 8 };
            }
        }
        uses.values().all(|&n| n == 1 + (1 << 8))
    }

    /// Area, and for a closed mesh the volume and centre of gravity, with
    /// coordinates multiplied by `scale`.
    pub fn properties(&self, scale: f64) -> MeshProperties {
        let mut area = 0.0;
        let mut volume = 0.0;
        let mut moment = DVec3::ZERO;
        for t in &self.triangles {
            let Some([a, b, c]) = self.corners(t) else {
                continue;
            };
            let (a, b, c) = (a * scale, b * scale, c * scale);
            area += 0.5 * (b - a).cross(c - a).length();
            // The signed tetrahedron to the origin.
            let v = a.dot(b.cross(c)) / 6.0;
            volume += v;
            moment += v * (a + b + c) / 4.0;
        }
        let closed = self.is_closed() && volume.abs() > 0.0;
        MeshProperties {
            area,
            volume: closed.then_some(volume),
            centroid: closed.then(|| moment / volume),
        }
    }

    /// The display mesh: every triangle as face 0 (a mesh is picked as a
    /// whole), coordinates multiplied by `scale`.
    pub fn display(&self, scale: f64) -> Mesh {
        let mut mesh = Mesh::default();
        for t in &self.triangles {
            if let Some([a, b, c]) = self.corners(t) {
                mesh.push_tri(a * scale, b * scale, c * scale, 0);
            }
        }
        mesh
    }

    /// The box around its vertices.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut it = self.vertices.iter();
        let first = *it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
    }
}

impl MeshBody {
    pub fn scale(&self) -> f64 {
        self.unit.mm()
    }

    pub fn display(&self) -> Mesh {
        self.mesh.display(self.scale())
    }

    pub fn properties(&self) -> MeshProperties {
        self.mesh.properties(self.scale())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_support::cube;

    #[test]
    fn a_closed_mesh_has_volume_area_and_centre() {
        let m = cube();
        assert!(m.is_closed());
        let p = m.properties(10.0);
        assert!((p.volume.unwrap() - 1000.0).abs() < 1e-9);
        assert!((p.area - 600.0).abs() < 1e-9);
        assert!((p.centroid.unwrap() - DVec3::splat(5.0)).length() < 1e-9);
    }

    #[test]
    fn an_open_mesh_has_only_an_area() {
        let mut m = cube();
        m.triangles.pop();
        assert!(!m.is_closed());
        let p = m.properties(1.0);
        assert_eq!(p.volume, None);
        assert!((p.area - 5.5).abs() < 1e-9);
    }
}
