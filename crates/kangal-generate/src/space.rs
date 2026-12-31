// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solid as a design space: its voxels, and what stands on its faces
//! carried over to them (docs/design/optimise-shape.md).

use crate::fill::{filled, FillError};
use glam::{DMat3, DVec3};
use kangal_implicit::{BrepDistance, DistanceLeaf, FaceDistance, Graph, Tape};
use kangal_topology::elastic::{Force, Hold, Model};
use kangal_topology::Cell;
use kangal_voxel::{threads, Frame, FrameError};
use std::fmt;
use std::sync::Arc;

/// Why a solid makes no design space.
#[derive(Clone, Debug, PartialEq)]
pub enum SpaceError {
    Frame(FrameError),
    /// The voxels are larger than its walls: none is half full.
    TooCoarse,
    /// Faces with no voxel at them.
    NoVoxelAt(&'static str),
    Stopped,
}

impl fmt::Display for SpaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpaceError::Frame(e) => e.fmt(f),
            SpaceError::TooCoarse => write!(f, "the voxels are too large for this body"),
            SpaceError::NoVoxelAt(what) => write!(
                f,
                "no voxel lies at the faces of {what}: use smaller voxels"
            ),
            SpaceError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for SpaceError {}

/// The voxels of a solid.
pub struct Space {
    pub model: Model,
    /// Free or empty, and kept once [`Space::keep`] says so.
    pub cells: Vec<Cell>,
    solid: Arc<BrepDistance>,
    /// Is the node a corner of a voxel that is not empty?
    solid_nodes: Vec<bool>,
}

impl Space {
    /// The voxels of side `cell` that `solid` fills at least half.
    pub fn new(
        solid: Arc<BrepDistance>,
        cell: f64,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Space, SpaceError> {
        Space::with_room(solid, cell, 0, stopped)
    }

    /// The same with `spare` empty voxels on every side.
    pub fn with_room(
        solid: Arc<BrepDistance>,
        cell: f64,
        spare: usize,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Space, SpaceError> {
        let room = solid.solid_distance().bounds();
        Space::within(solid, room, cell, spare, stopped)
    }

    /// The same on a grid about the box `lo` to `hi`, which holds the solid. That
    /// of its distance is larger than the solid by some of its size; the pieces of
    /// a solid that repeats are counted on its own.
    pub fn within(
        solid: Arc<BrepDistance>,
        (lo, hi): (DVec3, DVec3),
        cell: f64,
        spare: usize,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Space, SpaceError> {
        let frame = Frame::around(lo, hi, cell, spare).map_err(SpaceError::Frame)?;
        frame.check_dense().map_err(SpaceError::Frame)?;
        let mut graph = Graph::new();
        let leaf = graph.leaf(solid.clone());
        // A leaf alone is always an expression.
        let tape = Tape::new(&graph, leaf).map_err(|_| SpaceError::TooCoarse)?;
        let full = filled(&tape, frame, stopped).map_err(|e| match e {
            FillError::Frame(e) => SpaceError::Frame(e),
            FillError::Stopped => SpaceError::Stopped,
        })?;
        let of = |f: &f32| if *f >= 0.5 { Cell::Free } else { Cell::Empty };
        let cells: Vec<Cell> = full.values().iter().map(of).collect();
        if !cells.contains(&Cell::Free) {
            return Err(SpaceError::TooCoarse);
        }
        let model = Model::new(frame);
        let mut solid_nodes = vec![false; model.node_count()];
        for e in (0..cells.len()).filter(|e| cells[*e] == Cell::Free) {
            for n in model.corner_nodes(e) {
                solid_nodes[n] = true;
            }
        }
        Ok(Space {
            model,
            cells,
            solid,
            solid_nodes,
        })
    }

    pub(crate) fn solid(&self) -> &BrepDistance {
        &self.solid
    }

    pub(crate) fn away_from(&self, faces: &[usize]) -> FaceDistance {
        let shared = self.solid.shared();
        let most = faces.iter().max().map_or(0, |m| m + 1);
        let mut marked = vec![false; most.max(shared.face_count())];
        for f in faces {
            marked[*f] = true;
        }
        FaceDistance::new("faces", shared, marked)
    }

    /// The voxels whose middle is within `depth` of `faces`.
    pub fn cells_at(&self, faces: &[usize], depth: f64) -> Vec<usize> {
        let frame = self.model.frame;
        let own = self.away_from(faces);
        self.found(self.cells.len(), |e| {
            self.cells[e] != Cell::Empty && own.eval(frame.centre(frame.cube(e))) <= depth
        })
    }

    /// The nodes that stand for `faces`: one layer of them along an axis, and
    /// no gap where a face is oblique.
    pub fn nodes_at(&self, faces: &[usize]) -> Vec<usize> {
        let cell = self.model.frame.cell;
        let own = self.away_from(faces);
        self.found(self.solid_nodes.len(), |n| {
            if !self.solid_nodes[n] {
                return false;
            }
            let (away, slope) = own.eval_gradient(self.model.node(n));
            let across = slope.abs().element_sum().max(1e-6);
            away <= 0.501 * cell * across
        })
    }

    fn found(&self, count: usize, is: impl Fn(usize) -> bool + Sync) -> Vec<usize> {
        const PIECE: usize = 1024;
        let mut hit = vec![false; count];
        threads::pieces(&mut hit, PIECE, |piece, out| {
            for (n, h) in out.iter_mut().enumerate() {
                *h = is(piece * PIECE + n);
            }
        });
        (0..count).filter(|n| hit[*n]).collect()
    }

    /// Material stays within `depth` of `faces`, at least a layer of voxels.
    pub fn keep(&mut self, faces: &[usize], depth: f64) {
        let cell = self.model.frame.cell;
        for e in self.cells_at(faces, depth.max(cell)) {
            self.cells[e] = Cell::Kept;
        }
    }

    /// `faces` cannot move along `axes`.
    pub fn hold(&mut self, faces: &[usize], axes: [bool; 3]) -> Result<(), SpaceError> {
        let nodes = self.nodes_at(faces);
        if nodes.is_empty() {
            return Err(SpaceError::NoVoxelAt("a restraint"));
        }
        self.model.holds.push(Hold { nodes, axes });
        Ok(())
    }

    /// The forces at places near `faces` carried to the nodes there, each
    /// spread over `reach`. Their sum and their moment stay what they are.
    pub fn force(
        &self,
        faces: &[usize],
        forces: &[(DVec3, DVec3)],
        reach: f64,
    ) -> Result<Force, SpaceError> {
        let nodes = self.nodes_at(faces);
        if nodes.is_empty() {
            return Err(SpaceError::NoVoxelAt("a load"));
        }
        let places: Vec<DVec3> = nodes.iter().map(|n| self.model.node(*n)).collect();
        let own = carried(&places, forces, reach.max(self.model.frame.cell));
        Ok(Force {
            on: nodes.into_iter().zip(own).collect(),
        })
    }
}

/// `forces` at their places as forces on `nodes`: each goes to the nodes
/// within `reach`, the near ones most, else to the nearest. What this turns is
/// put right by a turning field over all nodes.
fn carried(nodes: &[DVec3], forces: &[(DVec3, DVec3)], reach: f64) -> Vec<DVec3> {
    let mut out = vec![DVec3::ZERO; nodes.len()];
    let mut parts: Vec<(usize, f64)> = Vec::new();
    for (at, force) in forces {
        parts.clear();
        let near = nodes.iter().enumerate();
        parts.extend(near.filter_map(|(n, p)| {
            let part = 1.0 - p.distance(*at) / reach;
            (part > 0.0).then_some((n, part))
        }));
        if parts.is_empty() {
            let off = |n: &usize| nodes[*n].distance_squared(*at);
            let nearest = (0..nodes.len()).min_by(|a, b| off(a).total_cmp(&off(b)));
            parts.extend(nearest.map(|n| (n, 1.0)));
        }
        let whole: f64 = parts.iter().map(|p| p.1).sum();
        for (n, part) in &parts {
            out[*n] += *force * (part / whole);
        }
    }
    let count = nodes.len().max(1) as f64;
    let middle = nodes.iter().sum::<DVec3>() / count;
    let turning = |all: &mut dyn Iterator<Item = (DVec3, DVec3)>| -> DVec3 {
        all.map(|(p, f)| (p - middle).cross(f)).sum()
    };
    let wanted = turning(&mut forces.iter().copied());
    let own = turning(&mut nodes.iter().copied().zip(out.iter().copied()));
    let mut inertia = DMat3::ZERO;
    for p in nodes {
        let r = *p - middle;
        inertia += DMat3::from_diagonal(DVec3::splat(r.length_squared()))
            - DMat3::from_cols(r * r.x, r * r.y, r * r.z);
    }
    // Nodes on one line cannot take a moment about it.
    let size = (inertia.x_axis.x + inertia.y_axis.y + inertia.z_axis.z) / 3.0;
    if size > 0.0 && inertia.determinant() > 1e-9 * size.powi(3) {
        let turn = inertia.inverse() * (wanted - own);
        for (f, p) in out.iter_mut().zip(nodes) {
            *f += turn.cross(*p - middle);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pressure that grows along a face keeps its sum and its moment.
    #[test]
    fn forces_keep_their_sum_and_moment() {
        let nodes: Vec<DVec3> = (0..36)
            .map(|n| DVec3::new((n % 6) as f64 * 2.0, (n / 6) as f64 * 2.0, 0.0))
            .collect();
        let forces: Vec<(DVec3, DVec3)> = (0..9)
            .map(|n| {
                let at = DVec3::new((n % 3) as f64 * 4.7, (n / 3) as f64 * 4.7, 0.3);
                (at, DVec3::new(0.5, 0.0, -1.0 - n as f64))
            })
            .collect();
        for reach in [0.01, 3.0] {
            let own = carried(&nodes, &forces, reach);
            let sum: DVec3 = own.iter().sum();
            let whole: DVec3 = forces.iter().map(|f| f.1).sum();
            assert!(sum.distance(whole) < 1e-9, "{sum} for {whole}");
            let turned: DVec3 = nodes.iter().zip(&own).map(|(p, f)| p.cross(*f)).sum();
            let wanted: DVec3 = forces.iter().map(|(p, f)| p.cross(*f)).sum();
            assert!(turned.distance(wanted) < 1e-9, "{turned} for {wanted}");
        }
    }
}
