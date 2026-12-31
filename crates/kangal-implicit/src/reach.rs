// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far from its surface the values of an expression are distances
//! (docs/design/voxel-grid.md): a stored grid holds them only in a band, so
//! growing it, or taking a wall from it, must stay inside the band.

use crate::dag::{Graph, NodeId, Op};

impl Graph {
    /// How far from the surface of `root` its values still tell distances
    /// apart. Infinite without a stored grid; below zero when an offset or a
    /// wall in the expression goes past the band of a grid it is made from.
    pub fn reach(&self, root: NodeId) -> f64 {
        let last = root.index().min(self.nodes().len().saturating_sub(1));
        let mut reach: Vec<f64> = Vec::with_capacity(last + 1);
        // Children come before the nodes that use them.
        for node in &self.nodes()[..=last] {
            let own = |n: NodeId| reach[n.index()];
            let least = |of: &[NodeId]| of.iter().map(|n| own(*n)).fold(f64::INFINITY, f64::min);
            let value = match &node.op {
                Op::Leaf(l) => self.leaves()[*l as usize].reach(),
                Op::Offset { a, distance } => spent(own(*a), distance.abs()),
                Op::Shell { a, thickness } => spent(own(*a), *thickness),
                Op::Scale { a, factor } => own(*a) * factor.min_element(),
                // A size read from a grid is a number, not a distance.
                Op::Lattice { .. } | Op::TpmsGraded { .. } => f64::INFINITY,
                Op::ShellField { a, .. } => own(*a),
                op => least(&op.children()),
            };
            reach.push(value);
        }
        reach.get(root.index()).copied().unwrap_or(f64::INFINITY)
    }
}

/// What is left of `reach` after a step of `by`; once past the band it stays
/// past it.
fn spent(reach: f64, by: f64) -> f64 {
    if reach < 0.0 {
        reach
    } else {
        reach - by
    }
}

#[cfg(test)]
mod tests {
    use crate::{Graph, GridLeaf};
    use glam::DVec3;
    use kangal_voxel::{Frame, Sparse};
    use std::sync::Arc;

    #[test]
    fn a_step_past_the_band_of_a_grid_is_seen() {
        let frame = Frame::around(DVec3::splat(-6.0), DVec3::splat(6.0), 0.5, 1).unwrap();
        let grid = Sparse::of(frame, 2.0, |p| p.length() - 4.0, &|| false).unwrap();
        let mut g = Graph::new();
        let stored = g.leaf(Arc::new(GridLeaf::distance("grid0", grid)));
        let near = g.offset(stored, -1.5).unwrap();
        let far = g.shell(near, 1.0).unwrap();
        let ball = g.sphere(3.0).unwrap();
        let both = g.union(ball, far).unwrap();
        assert!((g.reach(stored) - 2.0).abs() < 1e-6);
        assert!((g.reach(near) - 0.5).abs() < 1e-6);
        assert!(g.reach(far) < 0.0 && g.reach(both) < 0.0);
        assert_eq!(g.reach(ball), f64::INFINITY);
    }
}
