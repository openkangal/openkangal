// SPDX-License-Identifier: AGPL-3.0-or-later
//! What passes through a cut by the forces at the nodes: those of the
//! elements it crosses, on their nodes behind it. They balance on any mesh
//! (docs/design/analysis-cut-forces.md, "Forces at the nodes").

use crate::compute::solve_error;
use crate::structure::Load;
use crate::{AnalysisError, FreeStrain, Material, TONNE_PER_MM3};
use glam::{DMat3, DVec3};
use kangal_fe::NodeForces;
use kangal_field::Mesh;
use kangal_post::{Plane, Section};
use std::collections::{HashMap, HashSet};

/// A node this part of the size of the body off a plane lies in it.
const ON_IT: f64 = 1e-10;

/// A force on every part of the volume, N/mm³, that changes evenly with the
/// place: weight, turning, the gain of a turning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumePull {
    at_origin: DVec3,
    by_place: DMat3,
}

/// No pull. Not derived: a matrix is by default the one that changes nothing,
/// which here would be a pull that grows with the place.
impl Default for VolumePull {
    fn default() -> VolumePull {
        VolumePull {
            at_origin: DVec3::ZERO,
            by_place: DMat3::ZERO,
        }
    }
}

impl VolumePull {
    /// Of `load` on a material of `density` kg/m³; `None`: it does not pull at
    /// the volume.
    pub fn of(load: &Load, density: f64) -> Option<VolumePull> {
        let one = density * TONNE_PER_MM3;
        match *load {
            Load::Gravity { pull } => Some(VolumePull {
                at_origin: one * pull,
                by_place: DMat3::ZERO,
            }),
            Load::Spin {
                point,
                direction,
                speed,
                spin_up,
            } => {
                let axis = direction.normalize_or_zero();
                let (turning, gain) = (speed * axis, spin_up * axis);
                let on = |arm: DVec3| -turning.cross(turning.cross(arm)) - gain.cross(arm);
                let by_place = DMat3::from_cols(on(DVec3::X), on(DVec3::Y), on(DVec3::Z));
                Some(VolumePull {
                    at_origin: -one * (by_place * point),
                    by_place: by_place * one,
                })
            }
            _ => None,
        }
    }

    /// With `other`, `times` as large, beside it.
    #[must_use]
    pub fn with(self, other: VolumePull, times: f64) -> VolumePull {
        VolumePull {
            at_origin: self.at_origin + times * other.at_origin,
            by_place: self.by_place + other.by_place * times,
        }
    }

    fn at(&self, p: DVec3) -> DVec3 {
        self.at_origin + self.by_place * p
    }

    fn is_none(&self) -> bool {
        *self == VolumePull::default()
    }
}

/// The linear solution of a body, for the forces at its nodes.
#[derive(Clone, Debug)]
pub(crate) struct Solution {
    /// Three values per node.
    moved: Vec<f64>,
    /// At the nodes; empty: none.
    free: Vec<f64>,
    material: kangal_fe::Material,
    pull: VolumePull,
}

/// Force and moment about the origin of the part, on what is behind.
type Sum = [DVec3; 2];

/// Where the nodes are, seen from the plane.
struct Heights {
    of: Vec<f64>,
    edge: f64,
}

impl Heights {
    /// Is the node behind the plane? One in it is in front, or with `after`
    /// behind.
    fn behind(&self, n: u32, after: bool) -> bool {
        let h = self.of[n as usize];
        if after {
            h <= self.edge
        } else {
            h < -self.edge
        }
    }
}

impl Solution {
    pub(crate) fn new(
        mesh: &Mesh,
        displacement: &[DVec3],
        material: Material,
        free: FreeStrain,
        pull: VolumePull,
    ) -> Result<Solution, AnalysisError> {
        let count = mesh.nodes.len();
        if displacement.len() != count {
            return Err(AnalysisError::BadInput("the displacements"));
        }
        let free = match free {
            FreeStrain::Even(0.0) => Vec::new(),
            FreeStrain::Even(e) => vec![e; count],
            FreeStrain::AtNodes(all) if all.len() == count => all.to_vec(),
            FreeStrain::AtNodes(_) => return Err(AnalysisError::BadInput("the free strain")),
        };
        Ok(Solution {
            moved: displacement.iter().flat_map(DVec3::to_array).collect(),
            free,
            material: kangal_fe::Material {
                e: material.young,
                nu: material.poisson,
            },
            pull,
        })
    }

    /// What element `e` carries from the nodes in front to those behind, with
    /// the load that lies between those nodes and the plane.
    fn of_element(
        &self,
        mesh: &Mesh,
        nodes: &NodeForces,
        e: usize,
        heights: &Heights,
        after: bool,
    ) -> Result<Sum, AnalysisError> {
        let conn = mesh.element(e);
        let mut out = [DVec3::ZERO; 2];
        let mut add = |at: DVec3, force: DVec3| {
            out[0] += force;
            out[1] += at.cross(force);
        };
        let place = |n: u32| DVec3::from(mesh.nodes[n as usize]);
        let own = nodes.of(e).map_err(solve_error)?;
        for (&n, f) in conn.iter().zip(own) {
            if heights.behind(n, after) {
                add(place(n), -DVec3::from(f));
            }
        }
        if self.pull.is_none() {
            return Ok(out);
        }
        // A corner in the plane is on it, whatever rounding says.
        let level = |n: u32| {
            let h = heights.of[n as usize];
            if h.abs() <= heights.edge {
                0.0
            } else {
                h
            }
        };
        let corners = &conn[..mesh.element_type(e).corner_count()];
        let corners: Vec<f64> = corners.iter().map(|n| level(*n)).collect();
        let pull = |p: [f64; 3]| self.pull.at(p.into()).to_array();
        let spread = kangal_fe::spread(mesh, e, &corners, &pull).map_err(solve_error)?;
        for (&n, f) in conn.iter().zip(&spread.at_nodes) {
            if heights.behind(n, after) {
                add(place(n), DVec3::from(*f));
            }
        }
        out[0] -= DVec3::from(spread.behind[0]);
        out[1] -= DVec3::from(spread.behind[1]);
        Ok(out)
    }

    /// What passes through each of the `pieces` of a cut, given with their
    /// areas. The elements a piece lies in are its own.
    pub(crate) fn through(
        &self,
        mesh: &Mesh,
        plane: Plane,
        size: f64,
        pieces: &[(&Section, f64)],
    ) -> Result<Vec<Sum>, AnalysisError> {
        let heights = Heights {
            of: (mesh.nodes.iter())
                .map(|n| plane.height(DVec3::from(*n)))
                .collect(),
            edge: ON_IT * size,
        };
        let nodes = NodeForces::new(mesh, &self.material, &self.free, &self.moved);
        let nodes = nodes.map_err(solve_error)?;
        let count = mesh.element_count();
        let mut owner: HashMap<u32, usize> = HashMap::new();
        for (i, (piece, _)) in pieces.iter().enumerate() {
            for e in piece.sheet().elements() {
                owner.entry(e).or_insert(i);
            }
        }
        let largest = (0..pieces.len()).max_by(|a, b| pieces[*a].1.total_cmp(&pieces[*b].1));
        let mut out = vec![[DVec3::ZERO; 2]; pieces.len()];
        let mut met = vec![false; pieces.len()];
        let crossed = |e: usize, after: bool| {
            let conn = mesh.element(e);
            let first = heights.behind(conn[0], after);
            conn.iter().any(|n| heights.behind(*n, after) != first)
        };
        let mut add = |i: usize, own: Sum| {
            out[i][0] += own[0];
            out[i][1] += own[1];
        };
        for e in (0..count).filter(|e| crossed(*e, false)) {
            // A bent element may be crossed without a triangle in it.
            let Some(i) = owner.get(&(e as u32)).copied().or(largest) else {
                continue;
            };
            met[i] = true;
            add(i, self.of_element(mesh, &nodes, e, &heights, false)?);
        }
        // A piece along the outside of what lies in front: its nodes in the
        // plane stand for what is behind.
        for i in (0..pieces.len()).filter(|i| !met[*i]) {
            let own = pieces[i].0.sheet().elements();
            let level: HashSet<u32> = own
                .flat_map(|e| mesh.element(e as usize).iter().copied())
                .filter(|n| heights.behind(*n, true))
                .collect();
            for e in (0..count).filter(|e| crossed(*e, true)) {
                if mesh.element(e).iter().any(|n| level.contains(n)) {
                    add(i, self.of_element(mesh, &nodes, e, &heights, true)?);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 t/mm³ at 2 mm from its axis: 10 rad/s give 200 N/mm³ outwards, a
    /// gain of 5 rad/s² gives 10 N/mm³ against the turning.
    #[test]
    fn a_turning_pulls_outwards_and_against_its_gain() {
        let load = Load::Spin {
            point: DVec3::X,
            direction: DVec3::Z * 4.0,
            speed: 10.0,
            spin_up: 5.0,
        };
        let own = VolumePull::of(&load, 1.0 / TONNE_PER_MM3).unwrap();
        let wanted = DVec3::new(200.0, -10.0, 0.0);
        assert!(own.at(DVec3::X * 3.0).distance(wanted) < 1e-9);
        let twice = VolumePull::default().with(own, 2.0);
        assert!(twice.at(DVec3::X * 3.0).distance(2.0 * wanted) < 1e-9);
    }
}
