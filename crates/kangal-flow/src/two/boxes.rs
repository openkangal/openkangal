// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every cell as a box square to the axes, for the plane in it. A whole cell is that box; of
//! a cell cut by a wall it is one of the same middle and the same width between its sides.

use crate::mesh::Mesh;
use glam::DVec3;

pub(super) struct Boxes {
    /// Of each cell of fluid.
    pub size: Vec<DVec3>,
    /// The width across each face between cells, along two directions in it, and the
    /// directions.
    pub face: Vec<Across>,
    pub bound: Vec<Across>,
}

/// A face as an oblong.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Across {
    /// Unit, square to the face.
    pub unit: DVec3,
    pub ways: [DVec3; 2],
    pub widths: [f64; 2],
}

impl Boxes {
    pub fn new(mesh: &Mesh) -> Boxes {
        let mut seen = vec![DVec3::ZERO; mesh.fluid];
        for f in &mesh.faces {
            seen[f.from as usize] += f.area.abs();
            seen[f.to as usize] += f.area.abs();
        }
        for b in &mesh.bounds {
            seen[b.cell as usize] += b.area.abs();
        }
        let size: Vec<DVec3> = (seen.iter().zip(&mesh.volume))
            // Each direction is seen from two sides.
            .map(|(a, v)| *v / (*a * 0.5).max(DVec3::splat(f64::MIN_POSITIVE)))
            .collect();
        let across = |area: DVec3, near: DVec3| Across::new(area, near);
        let least = |a: u32, b: u32| size[a as usize].min(size[b as usize]);
        Boxes {
            face: (mesh.faces.iter())
                .map(|f| across(f.area, least(f.from, f.to)))
                .collect(),
            bound: (mesh.bounds.iter())
                .map(|b| across(b.area, size[b.cell as usize]))
                .collect(),
            size,
        }
    }
}

impl Across {
    fn new(area: DVec3, near: DVec3) -> Across {
        let size = area.length();
        let unit = area / size;
        let axis = (0..3).find(|k| unit[*k].abs() > 0.999);
        let (ways, wide) = match axis {
            Some(k) => {
                let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                ([DVec3::AXES[a], DVec3::AXES[b]], [near[a], near[b]])
            }
            None => (
                unit.any_orthonormal_pair().into(),
                [size.sqrt(), size.sqrt()],
            ),
        };
        // As large as the face is, in the shape of its cell.
        let by = (size / (wide[0] * wide[1])).sqrt();
        Across {
            unit,
            ways,
            widths: wide.map(|w| w * by),
        }
    }

    /// The normal of a plane and the size of the box as this face sees them, the box
    /// reaching `deep` behind the face.
    pub fn turned(&self, normal: DVec3, deep: f64) -> (DVec3, DVec3) {
        let [a, b] = self.ways;
        (
            DVec3::new(normal.dot(self.unit), normal.dot(a), normal.dot(b)),
            DVec3::new(deep, self.widths[0], self.widths[1]),
        )
    }
}
