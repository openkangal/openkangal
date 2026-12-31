// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pressure computed elsewhere, such as on the walls of a flow, as a load
//! of bodies with meshes of their own (docs/design/design-loop.md, "Results
//! that travel").

use super::check::refuse;
use crate::compute::condition_error;
use crate::supports::face_of_set;
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::conditions::{traction, LoadVector, Side};
use kangal_field::{Mesh, SkinValues};
use std::cell::Cell;

/// Triangles of a skin with the pressure (MPa, positive against the solid)
/// at its nodes, in the places of the bodies it loads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pressed {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    pub pressure: Vec<f64>,
}

/// How far a face may lie beside the skin, in sizes of its triangles: both
/// follow the same faces, each with its own corners.
const REACH: f64 = 0.5;
/// A face belongs to the skin where both look the same way, by the cosine
/// between them: it keeps the pressure off the faces round the corner.
const ALIKE: f64 = 0.5;

const NOWHERE: &str = "the pressure brought in lies on none of the faces: is the part where the \
                       other computation had it?";

impl Pressed {
    fn skin(&self) -> Result<SkinValues, AnalysisError> {
        let nodes: Vec<[f64; 3]> = self.nodes.iter().map(|n| n.to_array()).collect();
        SkinValues::new(&nodes, &self.triangles, &self.pressure)
            .map_err(|e| refuse(format!("the pressure brought in: {e}")))
    }

    pub(super) fn check(&self) -> Result<(), AnalysisError> {
        self.skin().map(|_| ())
    }

    /// Its forces on the nodes of each mesh; it has to reach one of them.
    pub(super) fn forces(&self, meshes: &[Mesh]) -> Result<Vec<LoadVector>, AnalysisError> {
        let (out, reached) = self.on(meshes.iter())?;
        match reached {
            0 => Err(refuse(NOWHERE.into())),
            _ => Ok(out),
        }
    }

    /// The mean pressure on every side of an element it reaches, for each
    /// mesh: for a load that turns with the faces.
    pub(super) fn on_sides(&self, meshes: &[Mesh]) -> Result<Vec<Vec<(Side, f64)>>, AnalysisError> {
        let skin = self.skin()?;
        let reach = REACH * skin.size();
        let near = |p: DVec3, normal: DVec3| {
            let found = skin.near(p.to_array())?;
            let fits = found.away <= reach && DVec3::from(found.normal).dot(normal) >= ALIKE;
            fits.then_some(found.value)
        };
        let mut out = Vec::with_capacity(meshes.len());
        for mesh in meshes {
            let sets = mesh.side_sets.iter();
            let sides = sets.filter(|(name, _)| face_of_set(name).is_some());
            let mut own = Vec::new();
            for side in sides.flat_map(|(_, sides)| sides) {
                // The pressure times the area, and the area; both of the
                // triangles between its corners.
                let (mut push, mut area, mut met) = (0.0, 0.0, false);
                for t in mesh.corner_triangles(side.0 as usize, side.1 as usize) {
                    let [a, b, c] = t.map(|n| DVec3::from(mesh.nodes[n as usize]));
                    let across = 0.5 * (b - a).cross(c - a);
                    let normal = across.normalize_or_zero();
                    // Exact for a pressure that changes evenly over it.
                    let at = |x: DVec3| (4.0 * x + (a + b + c - x)) / 6.0;
                    let values = [a, b, c].map(|x| near(at(x), normal));
                    met |= values.iter().any(Option::is_some);
                    let mean = values.iter().flatten().sum::<f64>() / 3.0;
                    push += across.length() * mean;
                    area += across.length();
                }
                if met && area > 0.0 {
                    own.push((*side, push / area));
                }
            }
            out.push(own);
        }
        match out.iter().all(Vec::is_empty) {
            true => Err(refuse(NOWHERE.into())),
            false => Ok(out),
        }
    }

    /// Its forces on the nodes of each mesh, and how many places of the faces
    /// lie on the skin.
    fn on<'m>(
        &self,
        meshes: impl Iterator<Item = &'m Mesh>,
    ) -> Result<(Vec<LoadVector>, usize), AnalysisError> {
        let skin = self.skin()?;
        let reach = REACH * skin.size();
        let reached = Cell::new(0);
        let mut out = Vec::new();
        for mesh in meshes {
            let faces = mesh
                .side_sets
                .iter()
                .filter(|(name, _)| face_of_set(name).is_some());
            let sides: Vec<Side> = faces.flat_map(|(_, sides)| sides).copied().collect();
            let own = traction(mesh, &sides, |p| {
                let normal = DVec3::from(p.normal);
                let near = skin
                    .near(p.position)
                    .filter(|n| n.away <= reach && DVec3::from(n.normal).dot(normal) >= ALIKE);
                let Some(near) = near else {
                    return [0.0; 3];
                };
                reached.set(reached.get() + 1);
                (-near.value * normal).to_array()
            })
            .map_err(condition_error)?;
            out.push(own);
        }
        Ok((out, reached.get()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::{ElementBlock, ElementType};

    /// One tetrahedron with corners at the origin and 10 mm along each axis;
    /// its face at z = 0 is the side set.
    fn corner() -> Mesh {
        let mut mesh = Mesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
            ],
            ..Mesh::default()
        };
        mesh.blocks.push(ElementBlock {
            ty: ElementType::Tet4,
            conn: vec![0, 1, 2, 3],
        });
        let below = kangal_field::TET_FACES
            .iter()
            .position(|f| !f.contains(&3))
            .unwrap();
        mesh.side_sets
            .insert("face:0".into(), vec![(0, below as u8)]);
        mesh
    }

    /// The square under it at `z`, looking down, with a pressure that grows
    /// along x.
    fn pressed(z: f64) -> Pressed {
        let nodes: Vec<DVec3> = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
            .map(|[x, y]| DVec3::new(x, y, z))
            .into();
        Pressed {
            pressure: nodes.iter().map(|n| 0.1 * n.x).collect(),
            nodes,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
        }
    }

    #[test]
    fn a_pressure_of_another_skin_gives_its_force() {
        let mesh = corner();
        let on = pressed(0.0).forces(&[mesh]).unwrap();
        let force: DVec3 = on[0].values().chunks_exact(3).map(DVec3::from_slice).sum();
        // The mean over the triangle is a third of that at its corner x = 10.
        let hand = 50.0 * 1.0 / 3.0;
        assert!((force - DVec3::Z * hand).length() < 1e-9, "{force}");
        // The same as one even pressure over the side, for one that turns.
        let sides = pressed(0.0).on_sides(&[corner()]).unwrap();
        assert_eq!(sides[0].len(), 1);
        assert!((sides[0][0].1 * 50.0 - hand).abs() < 1e-9, "{sides:?}");
    }

    #[test]
    fn a_skin_elsewhere_or_the_wrong_way_round_loads_nothing() {
        assert!(pressed(40.0).forces(&[corner()]).is_err());
        let mut turned = pressed(0.0);
        turned.triangles.iter_mut().for_each(|t| t.swap(1, 2));
        assert!(turned.forces(&[corner()]).is_err());
        let short = Pressed {
            pressure: vec![1.0],
            ..pressed(0.0)
        };
        assert!(short.check().is_err());
    }
}
