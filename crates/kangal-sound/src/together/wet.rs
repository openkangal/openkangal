// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a fluid touches a part. The two meshes need not match: every point
//! of a wet face of the fluid is taken to the nearest point of the faces of
//! the part. Design: `docs/design/sound.md`, "Together with what it holds".

use crate::room::Faces;
use crate::{SoundError, Space};
use kangal_field::{ElementSearch, Mesh};

/// A body of the part with the faces the fluid may touch.
#[derive(Clone, Copy, Debug)]
pub struct Walls<'a> {
    pub mesh: &'a Mesh,
    pub faces: &'a [(u32, u8)],
}

/// The integrals over the wet faces of the shape functions of the part, along
/// each axis times the normal out of the fluid, and those of the fluid.
#[derive(Clone, Debug)]
pub struct Wet {
    /// `(freedom of the part, node of the fluid, value)`.
    entries: Vec<(u32, u32, f64)>,
    fluid_nodes: usize,
    freedoms: usize,
    /// The area of the faces given, and of what of it lies on the part.
    pub area: f64,
    pub touching: f64,
}

impl Wet {
    /// Joins `faces` of the space to `bodies`, whose nodes are counted one
    /// body after the other. Points farther than `reach` from them stay
    /// rigid.
    pub fn of(
        space: &Space,
        faces: &Faces,
        bodies: &[Walls],
        reach: f64,
    ) -> Result<Wet, SoundError> {
        let mut searches = Vec::with_capacity(bodies.len());
        let mut freedoms = 0;
        for b in bodies {
            if !b.faces.is_empty() {
                let search = ElementSearch::on_faces(b.mesh, b.faces);
                searches.push((freedoms, search.map_err(|_| SoundError::BadMesh)?));
            }
            freedoms += 3 * b.mesh.nodes.len();
        }
        let mut wet = Wet {
            entries: Vec::new(),
            fluid_nodes: space.mesh.nodes.len(),
            freedoms,
            area: 0.0,
            touching: 0.0,
        };
        space.at_points(faces, |n, area, at, nodes| {
            let size = kangal_field::vec3::norm(area);
            wet.area += size;
            let found = (searches.iter())
                .filter_map(|(first, s)| Some((*first, s, s.nearest_on_skin(at)?)))
                .min_by(|a, b| a.2.distance.total_cmp(&b.2.distance));
            let Some((first, search, place)) = found.filter(|f| f.2.distance <= reach) else {
                return;
            };
            wet.touching += size;
            for (own, w) in search.weights(&place) {
                if w == 0.0 {
                    continue;
                }
                for (n, node) in n.iter().zip(nodes) {
                    if *n == 0.0 {
                        continue;
                    }
                    for (axis, a) in area.iter().enumerate() {
                        let freedom = (first + 3 * own as usize + axis) as u32;
                        wet.entries.push((freedom, *node, w * n * a));
                    }
                }
            }
        });
        if wet.touching == 0.0 {
            return Err(SoundError::BadReference(
                "a face of the part that touches the fluid".into(),
            ));
        }
        wet.sum_up();
        Ok(wet)
    }

    fn sum_up(&mut self) {
        self.entries.sort_unstable_by_key(|e| (e.0, e.1));
        self.entries.dedup_by(|next, kept| {
            let same = (next.0, next.1) == (kept.0, kept.1);
            if same {
                kept.2 += next.2;
            }
            same
        });
    }

    pub fn fluid_nodes(&self) -> usize {
        self.fluid_nodes
    }

    /// The forces of a pressure on the nodes of the part, three for each.
    pub fn pushed(&self, pressure: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.freedoms];
        for (f, n, v) in &self.entries {
            out[*f as usize] += v * pressure[*n as usize];
        }
        out
    }

    /// The volume a displacement of the part leaves, by the nodes of the
    /// fluid.
    pub fn moved(&self, displacement: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.fluid_nodes];
        for (f, n, v) in &self.entries {
            out[*n as usize] += v * displacement[*f as usize];
        }
        out
    }
}
