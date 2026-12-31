// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the nodes of one element do to it. In every element these forces and
//! their moments add up to nothing, whatever the mesh, and at a node those of
//! its elements add up to the load on it: a cut through a body told by them
//! is in balance (docs/design/analysis-cut-forces.md).

use crate::conditions::fitted::{at_corners, corner_weights, fitted};
use crate::conditions::quadrature::load_rule;
use crate::conditions::vector::{cross, dot};
use crate::directions::even_growth;
use crate::element::{gathered_with, gradients, stiffness_in};
use crate::elements::{solids, Points};
use crate::volume::{is_shared, Shared};
use crate::{FeError, Material};
use kangal_field::solid::{self, MOST_NODES};
use kangal_field::{ElementType, Mesh};

type V3 = [f64; 3];

/// The solution of a body, for the forces of the nodes on its elements.
pub struct NodeForces<'a> {
    mesh: &'a Mesh,
    d: [[f64; 6]; 6],
    free: &'a [f64],
    u: &'a [f64],
    points: Points,
}

impl<'a> NodeForces<'a> {
    /// `free`: the strain the material takes without stress at the nodes of the
    /// mesh, the same in every direction; empty for none. `u`: three values per
    /// node.
    pub fn new(
        mesh: &'a Mesh,
        material: &Material,
        free: &'a [f64],
        u: &'a [f64],
    ) -> Result<Self, FeError> {
        solids(mesh)?;
        if u.len() != 3 * mesh.nodes.len() || !(free.is_empty() || free.len() == mesh.nodes.len()) {
            return Err(FeError::BadReference);
        }
        Ok(NodeForces {
            mesh,
            d: material.elastic()?,
            free,
            u,
            points: Points::of(mesh),
        })
    }

    /// The forces of its nodes on element `e`, N: its stiffness times their
    /// motion, less what presses the free strain into it, both as the solver has
    /// them, so that they balance as its own do.
    pub fn of(&self, e: usize) -> Result<Vec<V3>, FeError> {
        let (ty, conn) = self.mesh.find_element(e).ok_or(FeError::BadReference)?;
        let nodes = &self.mesh.nodes;
        let own = stiffness_in(ty, nodes, conn, &self.d, self.points.alone(e));
        let own = own.ok_or(FeError::BadElement(e))?;
        let moved: Vec<f64> = (conn.iter())
            .flat_map(|&n| [0, 1, 2].map(|k| self.u[3 * n as usize + k]))
            .collect();
        let force = |row: &[f64]| row.iter().zip(&moved).map(|(k, u)| k * u).sum::<f64>();
        let flat: Vec<f64> = own.chunks_exact(moved.len()).map(force).collect();
        let mut out: Vec<V3> = flat.chunks_exact(3).map(|f| [f[0], f[1], f[2]]).collect();
        if conn
            .iter()
            .all(|&n| self.free.get(n as usize).is_none_or(|e| *e == 0.0))
        {
            return Ok(out);
        }
        let rise = fitted(self.mesh, e, |n| self.free[n as usize]);
        let mut free = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0].map(|on| rise.map(|v| on * v));
        if is_shared(ty, &self.d) {
            even_growth(&mut free);
        }
        let shared = Shared::of(ty, nodes, conn, &self.d);
        for (p, w) in self.points.rule(e, ty) {
            let (n, g, det) = gradients(ty, nodes, conn, p).ok_or(FeError::BadElement(e))?;
            let l = corner_weights(ty, &n);
            let strain = free.map(|own| at_corners(&own, &l) * w * det);
            let stress = (self.d).map(|row| row.iter().zip(strain).map(|(d, e)| d * e).sum());
            for (a, (out, g)) in out.iter_mut().zip(&g).enumerate() {
                let force = gathered_with(shared.as_ref(), a, g, &stress);
                (0..3).for_each(|i| out[i] -= force[i]);
            }
        }
        Ok(out)
    }
}

/// A force spread through the volume, in one element.
#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    /// Its share of each node, N.
    pub at_nodes: Vec<V3>,
    /// What of it lies behind the plane, and the moment of that about the
    /// origin.
    pub behind: [V3; 2],
}

/// `pull` (N/mm³ at a place) in element `e`. `heights`: of its corners in
/// front of a plane; the part behind it is cut off along straight edges, other
/// shapes than tetrahedra as the tetrahedra they are made of.
pub fn spread(
    mesh: &Mesh,
    e: usize,
    heights: &[f64],
    pull: &dyn Fn(V3) -> V3,
) -> Result<Spread, FeError> {
    let (ty, conn) = mesh.find_element(e).ok_or(FeError::BadReference)?;
    if heights.len() != ty.corner_count() {
        return Err(FeError::BadReference);
    }
    // The force on a small volume at `p`, with the shape functions and place.
    let at = |p: V3, w: f64| -> Result<([f64; MOST_NODES], V3, V3), FeError> {
        let (n, _, det) = gradients(ty, &mesh.nodes, conn, p).ok_or(FeError::BadElement(e))?;
        let mut x = [0.0; 3];
        for (&node, n) in conn.iter().zip(n) {
            (0..3).for_each(|i| x[i] += n * mesh.nodes[node as usize][i]);
        }
        Ok((n, x, pull(x).map(|f| f * w * det)))
    };
    let mut at_nodes = vec![[0.0; 3]; conn.len()];
    for (p, w) in load_rule(ty) {
        let (n, _, f) = at(p, w)?;
        for (out, n) in at_nodes.iter_mut().zip(n) {
            (0..3).for_each(|i| out[i] += n * f[i]);
        }
    }
    let rule = load_rule(ElementType::Tet10);
    let mut behind = [[0.0; 3]; 2];
    for tet in tets_of(ty) {
        let whole = tet.map(|c| solid::corners(ty)[c]);
        for corners in below(tet.map(|c| heights[c])) {
            let corners = corners.map(|p| within(&whole, p));
            let edge = |k: usize| -> V3 { std::array::from_fn(|i| corners[k][i] - corners[0][i]) };
            // Six times its part of the element.
            let part = dot(cross(edge(1), edge(2)), edge(3)).abs();
            for &(p, w) in &rule {
                let (_, x, f) = at(within(&corners, p), part * w)?;
                let turn = cross(x, f);
                for i in 0..3 {
                    behind[0][i] += f[i];
                    behind[1][i] += turn[i];
                }
            }
        }
    }
    Ok(Spread { at_nodes, behind })
}

/// The place `p` of the unit tetrahedron in the one with the corners `c`.
fn within(c: &[V3; 4], p: V3) -> V3 {
    std::array::from_fn(|i| {
        let along = |k: usize| p[k] * (c[k + 1][i] - c[0][i]);
        c[0][i] + along(0) + along(1) + along(2)
    })
}

/// The corners of the tetrahedra an element is made of.
fn tets_of(ty: ElementType) -> &'static [[usize; 4]] {
    match ty.linear() {
        ElementType::Hex8 => &[
            [0, 1, 2, 6],
            [0, 2, 3, 6],
            [0, 3, 7, 6],
            [0, 7, 4, 6],
            [0, 4, 5, 6],
            [0, 5, 1, 6],
        ],
        ElementType::Wedge6 => &[[0, 1, 2, 5], [0, 1, 4, 5], [0, 3, 4, 5]],
        ElementType::Pyramid5 => &[[0, 1, 2, 4], [0, 2, 3, 4]],
        _ => &[[0, 1, 2, 3]],
    }
}

/// The part of a tetrahedron behind a plane as tetrahedra, in its own
/// coordinates; `heights`: of the corners in front of the plane.
fn below(heights: [f64; 4]) -> Vec<[V3; 4]> {
    const CORNERS: [V3; 4] = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let (back, front): (Vec<usize>, Vec<usize>) = (0..4).partition(|&i| heights[i] < 0.0);
    // Where the plane meets the edge from a corner behind to one in front.
    let on = |a: usize, b: usize| -> V3 {
        let t = heights[a] / (heights[a] - heights[b]);
        std::array::from_fn(|i| CORNERS[a][i] + t * (CORNERS[b][i] - CORNERS[a][i]))
    };
    // Of a wedge between the triangles `a` and `b`.
    let wedge = |a: [V3; 3], b: [V3; 3]| {
        vec![
            [a[0], a[1], a[2], b[2]],
            [a[0], a[1], b[1], b[2]],
            [a[0], b[0], b[1], b[2]],
        ]
    };
    match (&back[..], &front[..]) {
        (&[], _) => Vec::new(),
        (_, &[]) => vec![CORNERS],
        (&[a], &[p, q, r]) => vec![[CORNERS[a], on(a, p), on(a, q), on(a, r)]],
        (&[a, b], &[p, q]) => wedge(
            [CORNERS[a], on(a, p), on(a, q)],
            [CORNERS[b], on(b, p), on(b, q)],
        ),
        (&[a, b, c], &[p]) => wedge([a, b, c].map(|k| CORNERS[k]), [a, b, c].map(|k| on(k, p))),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "node_forces_tests.rs"]
mod tests;
