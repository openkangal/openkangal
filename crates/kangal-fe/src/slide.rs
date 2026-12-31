// SPDX-License-Identifier: AGPL-3.0-or-later
//! Restraints along directions that are not global axes (a node that may
//! slide on an inclined or curved face): each such node gets its own
//! axes, the first ones along the blocked directions, and the element
//! matrices and loads are turned into them before the elimination. The
//! reduced matrix stays symmetric positive definite. Design:
//! `docs/design/simulation-core.md`.

use crate::{FeError, Problem};
use std::collections::BTreeMap;

/// Two blocked directions closer than this (sine of the angle) count as
/// one: nodes on the seam of two tangent faces get nearly equal normals.
const SAME_DIRECTION: f64 = 0.02;

/// The axes of one node: the rows are unit vectors, the first `blocked`
/// of them are the directions the node cannot move along.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Axes {
    pub rows: [[f64; 3]; 3],
    pub blocked: usize,
}

impl Axes {
    /// `v` in these axes.
    pub fn to_local(self, v: [f64; 3]) -> [f64; 3] {
        self.rows.map(|r| dot(r, v))
    }

    /// `v`, given in these axes, in the global ones.
    pub fn to_global(self, v: [f64; 3]) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (r, x) in self.rows.iter().zip(v) {
            for (o, c) in out.iter_mut().zip(r) {
                *o += c * x;
            }
        }
        out
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `v` without its parts along `basis`, as a unit vector; `None` when
/// (nearly) nothing is left.
pub(crate) fn orthogonal(v: [f64; 3], basis: &[[f64; 3]]) -> Option<[f64; 3]> {
    let length = dot(v, v).sqrt();
    if !(length > 0.0 && length.is_finite()) {
        return None;
    }
    let mut w = v.map(|x| x / length);
    // Twice, so the result is orthogonal to rounding.
    for _ in 0..2 {
        for b in basis {
            let along = dot(w, *b);
            for k in 0..3 {
                w[k] -= along * b[k];
            }
        }
    }
    let rest = dot(w, w).sqrt();
    (rest > SAME_DIRECTION).then(|| w.map(|x| x / rest))
}

/// The axes of every node with a blocked direction. A global restraint of
/// such a node becomes one more direction, so a node on the border of a
/// clamped and a sliding face stays clamped.
pub(crate) fn node_axes(problem: &Problem) -> Result<BTreeMap<u32, Axes>, FeError> {
    let mut directions: BTreeMap<u32, Vec<[f64; 3]>> = BTreeMap::new();
    for &(node, normal) in &problem.slides {
        directions.entry(node).or_default().push(normal);
    }
    for r in &problem.restraints {
        let Some(list) = directions.get_mut(&r.node) else {
            continue;
        };
        if r.dof > 2 {
            return Err(FeError::BadReference);
        }
        if r.value != 0.0 {
            // An enforced displacement on a node with its own axes.
            return Err(FeError::Unsupported);
        }
        let mut axis = [0.0; 3];
        axis[r.dof as usize] = 1.0;
        list.push(axis);
    }
    let mut out = BTreeMap::new();
    for (node, list) in directions {
        let mut rows: Vec<[f64; 3]> = Vec::with_capacity(3);
        for d in list {
            if let Some(w) = orthogonal(d, &rows) {
                rows.push(w);
            }
        }
        let blocked = rows.len();
        if blocked == 0 {
            return Err(FeError::BadReference);
        }
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            if rows.len() < 3 {
                // Skips an axis that is nearly in the span already.
                if let Some(w) = orthogonal(axis, &rows) {
                    rows.push(w);
                }
            }
        }
        let rows: [[f64; 3]; 3] = rows.try_into().map_err(|_| FeError::BadReference)?;
        out.insert(node, Axes { rows, blocked });
    }
    Ok(out)
}

/// Turns the element matrix `ke` (row-major, 3 rows per node of `conn`)
/// into the axes of its nodes: `T K Tᵀ`.
pub(crate) fn turn_matrix(ke: &mut [f64], conn: &[u32], axes: &BTreeMap<u32, Axes>) {
    let n = 3 * conn.len();
    for (a, node) in conn.iter().enumerate() {
        let Some(ax) = axes.get(node) else {
            continue;
        };
        for c in 0..n {
            let v = ax.to_local([0, 1, 2].map(|i| ke[(3 * a + i) * n + c]));
            for (i, x) in v.into_iter().enumerate() {
                ke[(3 * a + i) * n + c] = x;
            }
        }
        for r in 0..n {
            let v = ax.to_local([0, 1, 2].map(|i| ke[r * n + 3 * a + i]));
            for (i, x) in v.into_iter().enumerate() {
                ke[r * n + 3 * a + i] = x;
            }
        }
    }
}

/// Applies `turn` to the part of `v` (3 values per node) of each node
/// with its own axes.
pub(crate) fn turn_vector(
    v: &mut [f64],
    axes: &BTreeMap<u32, Axes>,
    turn: impl Fn(Axes, [f64; 3]) -> [f64; 3],
) {
    for (&node, &ax) in axes {
        let at = 3 * node as usize;
        let w = turn(ax, [v[at], v[at + 1], v[at + 2]]);
        v[at..at + 3].copy_from_slice(&w);
    }
}
