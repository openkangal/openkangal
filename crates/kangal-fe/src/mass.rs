// SPDX-License-Identifier: AGPL-3.0-or-later
//! The consistent mass matrix. The three directions do not mix and have the
//! same numbers, so it is stored with one number per pair of nodes. Design:
//! `docs/design/simulation-core.md`, "Modes".

use crate::assembly::{poll, Graph};
use crate::element::{collapsed, gradients, is_straight, shape, solid_of};
use crate::elements::solids;
use crate::FeError;
use kangal_field::solid::product_rule;
use kangal_field::{ElementType, Mesh};
use kangal_linsolve::Csr;

/// Gauss-Legendre 5-point rule on `[0, 1]`.
fn gauss5() -> ([f64; 5], [f64; 5]) {
    let root = (10.0f64 / 7.0).sqrt();
    let near = (5.0 - 2.0 * root).sqrt() / 6.0;
    let far = (5.0 + 2.0 * root).sqrt() / 6.0;
    let seventy = 13.0 * 70f64.sqrt();
    let (inner, outer) = ((322.0 + seventy) / 1800.0, (322.0 - seventy) / 1800.0);
    (
        [0.5 - far, 0.5 - near, 0.5, 0.5 + near, 0.5 + far],
        [outer, inner, 64.0 / 225.0, inner, outer],
    )
}

/// What the elements of one type share: the rule, and of tetrahedra the matrix
/// of the element of Jacobian 1, which every straight-sided one is a multiple
/// of.
pub(crate) struct Rule {
    ty: ElementType,
    /// Exact to degree 7, the product of two parabolic functions and the
    /// Jacobian of a curved parabolic element. (The rule of the stiffness
    /// stops at 3.)
    points: Vec<([f64; 3], f64)>,
    unit: Vec<f64>,
}

/// The points of the mass of a bent element.
pub(crate) fn mass_rule(ty: ElementType) -> Vec<([f64; 3], f64)> {
    if !ty.is_tet() {
        return product_rule(ty);
    }
    let (x, w) = gauss5();
    collapsed(&x, &w)
}

impl Rule {
    pub fn new(ty: ElementType) -> Rule {
        let n = ty.node_count();
        let mut out = Rule {
            ty,
            points: mass_rule(ty),
            unit: vec![0.0; n * n],
        };
        for &(p, w) in &out.points {
            add(&mut out.unit, n, &shape(ty, p).0, w);
        }
        out
    }

    /// The matrix of an element of density 1, row-major, a row per node.
    /// `None` for a bad Jacobian.
    pub fn element(&self, nodes: &[[f64; 3]], conn: &[u32]) -> Option<Vec<f64>> {
        if !self.ty.is_tet() {
            return solid_of(self.ty, nodes, conn).products();
        }
        let n = conn.len();
        if is_straight(self.ty, nodes, conn) {
            let det = gradients(self.ty, nodes, conn, [0.25; 3])?.2;
            return Some(self.unit.iter().map(|m| m * det).collect());
        }
        let mut out = vec![0.0; n * n];
        for &(p, w) in &self.points {
            let (shapes, _, det) = gradients(self.ty, nodes, conn, p)?;
            add(&mut out, n, &shapes, w * det);
        }
        Some(out)
    }
}

/// `m += w N Nᵀ`.
fn add(m: &mut [f64], n: usize, shapes: &[f64], w: f64) {
    for a in 0..n {
        for b in 0..n {
            m[a * n + b] += w * shapes[a] * shapes[b];
        }
    }
}

/// The consistent mass matrix of element `element` for the density
/// 1: one number per pair of its nodes, row-major. Its sum is the volume.
pub fn element_mass(mesh: &Mesh, element: usize) -> Result<Vec<f64>, FeError> {
    let block = solids(mesh)?;
    if element >= block.len() {
        return Err(FeError::BadReference);
    }
    Rule::new(block.ty(element))
        .element(&mesh.nodes, block.element(element))
        .ok_or(FeError::BadElement(element))
}

/// The mass matrix of the mesh, with the structure of `graph`.
pub(crate) fn assemble(
    mesh: &Mesh,
    density: f64,
    graph: &Graph,
    stopped: &dyn Fn() -> bool,
) -> Result<Csr, FeError> {
    let rules: Vec<Rule> = mesh.blocks.iter().map(|b| Rule::new(b.ty)).collect();
    let mut vals = vec![0.0; graph.indices.len()];
    for (e, ty, conn) in mesh.elements() {
        poll(e, stopped)?;
        let me = (rules.iter().find(|r| r.ty == ty))
            .ok_or(FeError::Unsupported)?
            .element(&mesh.nodes, conn)
            .ok_or(FeError::BadElement(e))?;
        for (a, &r) in conn.iter().enumerate() {
            for (b, &c) in conn.iter().enumerate() {
                vals[graph.position(r, c)] += density * me[a * conn.len() + b];
            }
        }
    }
    let n = mesh.nodes.len();
    Ok(Csr {
        nrows: n,
        ncols: n,
        indptr: graph.indptr.clone(),
        indices: graph.indices.clone(),
        vals,
    })
}
