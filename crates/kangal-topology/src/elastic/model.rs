// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds a body on a grid and what loads it.

use super::grid::Lattice;
use super::ElasticError;
use glam::{DMat3, DVec3};
use kangal_voxel::Frame;

/// Nodes that cannot move along some axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    pub nodes: Vec<usize>,
    /// Along x, y and z.
    pub axes: [bool; 3],
}

/// One load: forces on nodes, N.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Force {
    pub on: Vec<(usize, DVec3)>,
}

/// A grid of voxels with what holds it. Nodes are the corners of the voxels,
/// numbered x first, then y, then z.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub frame: Frame,
    pub holds: Vec<Hold>,
}

impl Model {
    pub fn new(frame: Frame) -> Model {
        Model {
            frame,
            holds: Vec::new(),
        }
    }

    pub(crate) fn lattice(&self) -> Lattice {
        Lattice {
            cubes: self.frame.dims,
        }
    }

    pub fn node_count(&self) -> usize {
        self.lattice().node_count()
    }

    /// Where a node is.
    pub fn node(&self, node: usize) -> DVec3 {
        let [nx, ny, _] = self.lattice().nodes();
        let at = DVec3::new(
            (node % nx) as f64,
            (node / nx % ny) as f64,
            (node / (nx * ny)) as f64,
        );
        self.frame.origin + at * self.frame.cell
    }

    /// The nodes for whose places `pick` says so.
    pub fn nodes_where(&self, pick: impl Fn(DVec3) -> bool) -> Vec<usize> {
        (0..self.node_count())
            .filter(|&n| pick(self.node(n)))
            .collect()
    }

    /// The eight corners of voxel `e`; bit `x`, `y`, `z` of the place tells
    /// the end along the axis.
    pub fn corner_nodes(&self, e: usize) -> [usize; 8] {
        let [nx, ny, _] = self.lattice().nodes();
        let at = self.frame.cube(e);
        std::array::from_fn(|a| {
            let n = Lattice::corner(at, a);
            n[0] + nx * (n[1] + ny * n[2])
        })
    }

    /// The corners of the voxels `cells`, each with the number of these
    /// voxels it belongs to.
    pub fn corners(&self, cells: impl IntoIterator<Item = usize>) -> Vec<(usize, u32)> {
        let mut all: Vec<usize> = cells
            .into_iter()
            .flat_map(|e| self.corner_nodes(e))
            .collect();
        all.sort_unstable();
        all.chunk_by(|a, b| a == b)
            .map(|same| (same[0], same.len() as u32))
            .collect()
    }

    /// Holds all corners of the voxels `cells`.
    pub fn hold_cells(&mut self, cells: impl IntoIterator<Item = usize>, axes: [bool; 3]) {
        let nodes = self.corners(cells).into_iter().map(|(n, _)| n).collect();
        self.holds.push(Hold { nodes, axes });
    }

    /// Holds the nodes for whose places `pick` says so.
    pub fn hold_where(&mut self, pick: impl Fn(DVec3) -> bool, axes: [bool; 3]) {
        let nodes = self.nodes_where(pick);
        self.holds.push(Hold { nodes, axes });
    }

    /// Keeps every node in its layer: a sheet that bears in its plane.
    pub fn hold_plane(&mut self) {
        self.hold_where(|_| true, [false, false, true]);
    }

    /// 1 for every displacement that is free, 0 for the held ones.
    pub(crate) fn free(&self) -> Result<Vec<f32>, ElasticError> {
        let lattice = self.lattice();
        let mut free = vec![1f32; lattice.size()];
        for hold in &self.holds {
            for &node in &hold.nodes {
                for c in (0..3).filter(|&c| hold.axes[c]) {
                    free[lattice.place_of(node, c)] = 0.0;
                }
            }
        }
        if free.iter().all(|f| *f != 0.0) {
            return Err(ElasticError::NoHold);
        }
        Ok(free)
    }

    /// A force and a moment about `about` spread over the voxels `cells`:
    /// each corner takes a part for every voxel, the moment as a turning
    /// field that grows with the distance from their middle.
    pub fn spread(
        &self,
        cells: impl IntoIterator<Item = usize>,
        force: DVec3,
        moment: DVec3,
        about: DVec3,
    ) -> Force {
        let corners = self.corners(cells);
        let whole: f64 = corners.iter().map(|(_, w)| f64::from(*w)).sum();
        if whole == 0.0 {
            return Force::default();
        }
        let part = |w: u32| f64::from(w) / whole;
        let middle: DVec3 = corners.iter().map(|(n, w)| self.node(*n) * part(*w)).sum();
        // f = part (F + turn × r) with Σ r × (turn × r) part = the moment
        // about the middle.
        let mut inertia = DMat3::ZERO;
        for (n, w) in &corners {
            let r = self.node(*n) - middle;
            let own = DMat3::from_diagonal(DVec3::splat(r.length_squared()))
                - DMat3::from_cols(r * r.x, r * r.y, r * r.z);
            inertia += own * part(*w);
        }
        let left = moment + (about - middle).cross(force);
        let turn = if left.length() > 0.0 && inertia.determinant().abs() > 0.0 {
            inertia.inverse() * left
        } else {
            DVec3::ZERO
        };
        let on = corners
            .iter()
            .map(|(n, w)| {
                let r = self.node(*n) - middle;
                (*n, (force + turn.cross(r)) * part(*w))
            })
            .collect();
        Force { on }
    }
}

impl Force {
    /// The same force on each of the nodes, `total` in all.
    pub fn on_nodes(nodes: &[usize], total: DVec3) -> Force {
        let part = total / nodes.len().max(1) as f64;
        Force {
            on: nodes.iter().map(|&n| (n, part)).collect(),
        }
    }

    /// The sum of the forces.
    pub fn total(&self) -> DVec3 {
        self.on.iter().map(|(_, f)| *f).sum()
    }
}
