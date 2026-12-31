// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links between a point with six freedoms and the nodes of a face: rigid
//! (the face moves as one piece with the point) and spreading (the point
//! follows the average motion of the face, so its load arrives as a
//! smooth traction with exactly the same force and moment).
//! Design: `docs/design/mesh-connections.md`.

use super::equations::ConstraintSet;
use super::error::CouplingError;
use super::tie::FaceRef;
use super::vec3::{add_scaled, cross, dot, sub, turn_rows, AXES, V3};
use super::zone::Zone;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Rigid,
    Spreading,
}

/// A link of the point number `point` to a face.
#[derive(Clone, Debug)]
pub struct Link {
    pub name: String,
    pub point: usize,
    pub face: FaceRef,
    pub kind: LinkKind,
    /// Only the part of the face in here takes part; `None`: all of it.
    pub zone: Option<Zone>,
}

/// The point end of a link: its place and its first freedom (three
/// displacements, then three rotations).
#[derive(Clone, Copy)]
pub(crate) struct End {
    pub place: V3,
    pub freedom: usize,
}

/// A node of the face: number, place, share of the area.
pub(crate) type Linked = (usize, V3, f64);

/// `u_i = u_p + θ × (x_i - x_p)` for every node.
pub(crate) fn rigid(set: &mut ConstraintSet, group: u32, end: End, nodes: &[Linked]) {
    for &(node, place, _) in nodes {
        let arms = turn_rows(sub(place, end.place));
        for (k, arm) in arms.iter().enumerate() {
            let mut of = vec![(end.freedom + k, 1.0)];
            for (a, &c) in arm.iter().enumerate() {
                if c != 0.0 {
                    of.push((end.freedom + 3 + a, c));
                }
            }
            set.follow(group, 3 * node + k, &of, 0.0);
        }
    }
}

/// The motion of the point is the average over the face, weighted with
/// the share of area of each node: the best fitting rigid motion.
pub(crate) fn spreading(
    set: &mut ConstraintSet,
    group: u32,
    end: End,
    nodes: &[Linked],
) -> Result<(), CouplingError> {
    let line = || CouplingError::LineLink(set.groups[group as usize].clone());
    let total: f64 = nodes.iter().map(|n| n.2).sum();
    if !(total > 0.0 && total.is_finite()) {
        return Err(line());
    }
    let mut centre = [0.0; 3];
    for n in nodes {
        centre = add_scaled(centre, n.2 / total, n.1);
    }
    // Second moment of the weights: Σ w (r² 1 - r rᵀ).
    let mut inertia = [[0.0; 3]; 3];
    for n in nodes {
        let r = sub(n.1, centre);
        for i in 0..3 {
            for j in 0..3 {
                let same = if i == j { dot(r, r) } else { 0.0 };
                inertia[i][j] += n.2 / total * (same - r[i] * r[j]);
            }
        }
    }
    let inverse = inverse(&inertia).ok_or_else(line)?;
    let arms = turn_rows(sub(end.place, centre));
    for k in 0..3 {
        let mut of: Vec<(usize, f64)> = nodes.iter().map(|n| (3 * n.0 + k, n.2 / total)).collect();
        of.extend((0..3).map(|a| (end.freedom + 3 + a, arms[k][a])));
        of.retain(|t| t.1 != 0.0);
        set.follow(group, end.freedom + k, &of, 0.0);
    }
    for k in 0..3 {
        let mut of = Vec::with_capacity(3 * nodes.len());
        for n in nodes {
            let r = sub(n.1, centre);
            for (m, axis) in AXES.into_iter().enumerate() {
                let c = n.2 / total * dot(inverse[k], cross(r, axis));
                if c != 0.0 {
                    of.push((3 * n.0 + m, c));
                }
            }
        }
        set.follow(group, end.freedom + 3 + k, &of, 0.0);
    }
    Ok(())
}

/// Inverse of a symmetric matrix; `None` when it has a direction without
/// extent (all nodes on a line).
fn inverse(m: &[V3; 3]) -> Option<[V3; 3]> {
    let c = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let det = dot(m[0], c[0]);
    let trace = m[0][0] + m[1][1] + m[2][2];
    if !(trace > 0.0 && det > 1e-9 * trace.powi(3)) {
        return None;
    }
    // Rows of the inverse; `c` holds its columns, equal by symmetry.
    Some(c.map(|r| r.map(|x| x / det)))
}
