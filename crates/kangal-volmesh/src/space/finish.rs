// SPDX-License-Identifier: AGPL-3.0-or-later
//! The finished mesh: which body every element belongs to, the skins of the
//! bodies and the outside of the room as triangles.

use super::build::Builder;
use super::room::OuterSide;
use super::{OuterTriangle, SkinTriangle, SpaceMesh};
use crate::delaunay::SUPER;
use crate::MeshError;

/// Outside the room.
const NOWHERE: u32 = u32::MAX;

impl Builder<'_> {
    pub(super) fn finish(self) -> Result<SpaceMesh, MeshError> {
        let room = self.shapes.len() as u32;
        let region: Vec<u32> = (0..self.dt.tets.len())
            .map(|t| match self.tet(t) {
                Some(v) if self.is_in(&v, room) => {
                    let body = (0..room).find(|b| self.is_in(&v, *b));
                    body.or_else(|| self.squeezed(&v)).map_or(0, |b| b + 1)
                }
                _ => NOWHERE,
            })
            .collect();
        for b in 0..room {
            if !region.contains(&(b + 1)) {
                return Err(MeshError::Recovery(format!(
                    "body {} is too thin for the size of its elements, or lies inside another one",
                    b + 1
                )));
            }
        }
        let mut number = vec![u32::MAX; self.nodes.len()];
        let mut out = SpaceMesh {
            skins: vec![Vec::new(); room as usize],
            notes: self.notes.clone(),
            ..SpaceMesh::default()
        };
        for t in (0..region.len()).filter(|t| region[*t] != NOWHERE) {
            let Some(v) = self.tet(t) else { continue };
            let mut ids = v.map(|v| {
                if number[v] == u32::MAX {
                    number[v] = out.nodes.len() as u32;
                    out.nodes.push(self.at(v));
                }
                number[v]
            });
            let p = v.map(|v| self.at(v));
            if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]) < 0.0 {
                ids.swap(1, 2);
            }
            out.tets.push(ids);
            out.region.push(region[t]);
        }
        let mut unclear = 0usize;
        for t in (0..region.len()).filter(|t| region[*t] != NOWHERE) {
            for k in 0..4 {
                let beside = self.dt.tets[t].n[k] as usize;
                let other = region.get(beside).copied().unwrap_or(NOWHERE);
                if other == region[t] {
                    continue;
                }
                let own = self.dt.face(t as u32, k).map(|v| (v - SUPER) as usize);
                let nodes = own.map(|v| number[v]);
                if other == NOWHERE {
                    let side = self.outer_side(own).unwrap_or_else(|| {
                        unclear += 1;
                        self.nearest_side(own)
                    });
                    out.outer.push(OuterTriangle { nodes, side });
                }
                if region[t] > 0 {
                    let body = region[t] - 1;
                    let face = self.common_face(own, body).unwrap_or_else(|| {
                        unclear += 1;
                        let middle = (self.at(own[0]) + self.at(own[1]) + self.at(own[2])) / 3.0;
                        let faces = self.shapes[body as usize].nearest(middle).1;
                        faces.first().map_or(0, |f| *f as u32)
                    });
                    out.skins[body as usize].push(SkinTriangle {
                        nodes,
                        face: face as usize,
                    });
                }
            }
        }
        if unclear > 0 {
            out.notes.push(format!(
                "{unclear} triangles of the skins cut across an edge; smaller elements follow it"
            ));
        }
        Ok(out)
    }

    /// The body of an element between two that touch. Their common wall is
    /// made of chords: an element of the outer one with all corners on its
    /// surface can have its middle on or in the inner one, which in turn it has a
    /// corner outside of. Neither takes it by its middle, but it is not room.
    fn squeezed(&self, v: &[usize; 4]) -> Option<u32> {
        let mut bodies = 0..self.shapes.len() as u32;
        let middle = self.centre(v);
        if bodies.clone().all(|b| self.signed(b, middle) > 0.0) {
            return None;
        }
        let holds = |b: &u32| v.iter().all(|v| self.nodes[*v].sides[*b as usize] <= 0);
        bodies.find(holds)
    }

    fn outer_side(&self, nodes: [usize; 3]) -> Option<OuterSide> {
        let n = self.common_face(nodes, self.shapes.len() as u32)?;
        OuterSide::ALL.get(n as usize).copied()
    }

    fn nearest_side(&self, nodes: [usize; 3]) -> OuterSide {
        let middle = (self.at(nodes[0]) + self.at(nodes[1]) + self.at(nodes[2])) / 3.0;
        let off = |s: &OuterSide| self.room.beyond(*s, middle).abs();
        self.room
            .sides()
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .unwrap_or(OuterSide::Round)
    }
}
