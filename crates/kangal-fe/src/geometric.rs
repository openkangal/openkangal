// SPDX-License-Identifier: AGPL-3.0-or-later
//! The geometric stiffness: what the stress a body stands under adds to its
//! stiffness against small motions (a taut string is stiff, a pressed strut
//! soft). The three directions do not mix and have the same numbers, as in
//! the mass matrix. Design: `docs/design/simulation-core.md`, "Modes".

use crate::assembly::{poll, Graph};
use crate::conditions::fitted::corner_weights;
use crate::directions::{ElementLaw, Laws};
use crate::element::{gradients, strains_at};
use crate::elements::{solids, Points};
use crate::shapes::add_strain;
use crate::volume::{is_shared, with_growth};
use crate::{FeError, Material};
use kangal_field::solid::centre;
use kangal_field::Mesh;
use kangal_linsolve::{Block, Csr};

/// The state a body stands under.
#[derive(Clone, Debug, Default)]
pub struct Prestress {
    /// Three values per node.
    pub displacement: Vec<f64>,
    /// The strain it wants to take in every direction, from its warming.
    pub free_strain: f64,
    /// More of it at each node, where the warming is not even; empty: none.
    pub uneven_strain: Vec<f64>,
    /// What the pull of its turning on each mass gains with the place, turned
    /// round, in 1/s², row after row: `sum w² (a aᵀ - 1)` over the lines `a`
    /// it turns about; zero: it does not turn. It is no stress: the studies
    /// that know the mass count it beside the geometric stiffness.
    pub pull: Block,
}

impl Prestress {
    pub(crate) fn turns(&self) -> bool {
        self.pull != [0.0; 9]
    }

    fn fits(&self, nodes: usize) -> bool {
        let uneven = self.uneven_strain.len();
        self.displacement.len() == 3 * nodes && (uneven == 0 || uneven == nodes)
    }

    /// The strain it wants to take at a point with the shape functions `n`.
    fn free_at(&self, conn: &[u32], n: &[f64]) -> f64 {
        if self.uneven_strain.is_empty() {
            return self.free_strain;
        }
        let own = conn.iter().map(|&c| self.uneven_strain[c as usize]);
        self.free_strain + own.zip(n).map(|(e, n)| e * n).sum::<f64>()
    }
}

/// The geometric stiffness of `mesh`, one number per pair of nodes, with the
/// structure of `graph`.
pub(crate) fn assemble(
    mesh: &Mesh,
    laws: &Laws,
    state: &Prestress,
    graph: &Graph,
    stopped: &dyn Fn() -> bool,
) -> Result<Csr, FeError> {
    let n = mesh.nodes.len();
    if !state.fits(n) {
        return Err(FeError::BadReference);
    }
    let block = solids(mesh)?;
    let points = Points::of(mesh);
    let mut vals = vec![0.0; graph.indices.len()];
    for (e, _, conn) in block.all() {
        poll(e, stopped)?;
        let own = of_element(mesh, &laws.of(mesh, e), state, &points, e)?;
        for (&r, row) in conn.iter().zip(own.chunks_exact(conn.len())) {
            for (&c, own) in conn.iter().zip(row) {
                vals[graph.position(r, c)] += own;
            }
        }
    }
    Ok(Csr {
        nrows: n,
        ncols: n,
        indptr: graph.indptr.clone(),
        indices: graph.indices.clone(),
        vals,
    })
}

/// The geometric stiffness of each element, one number per pair of its
/// nodes, row after row.
pub fn element_geometrics<'a>(
    mesh: &'a Mesh,
    material: &Material,
    state: &'a Prestress,
) -> Result<impl Iterator<Item = Result<Vec<f64>, FeError>> + 'a, FeError> {
    if !state.fits(mesh.nodes.len()) {
        return Err(FeError::BadReference);
    }
    let laws = Laws::Even(material.elastic()?);
    let points = Points::of(mesh);
    let all = 0..mesh.element_count();
    Ok(all.map(move |e| of_element(mesh, &laws.of(mesh, e), state, &points, e)))
}

/// That of element `e` with its law.
fn of_element(
    mesh: &Mesh,
    law: &ElementLaw,
    state: &Prestress,
    points: &Points,
    e: usize,
) -> Result<Vec<f64>, FeError> {
    let (ty, conn) = (mesh.element_type(e), mesh.element(e));
    let rule = points.rule(e, ty);
    let places: Vec<_> = rule.iter().map(|(p, _)| *p).collect();
    let u = &state.displacement;
    let strains = strains_at(ty, &mesh.nodes, conn, &law.d, u, &places);
    let strains = strains.ok_or(FeError::BadElement(e))?;
    let mut out = vec![0.0; conn.len() * conn.len()];
    // The strain that carries stress at each point, with what it is summed with.
    let mut at = Vec::with_capacity(places.len());
    for ((p, w), strain) in rule.into_iter().zip(strains) {
        let (shapes, g, det) = gradients(ty, &mesh.nodes, conn, p).ok_or(FeError::BadElement(e))?;
        let carried = without(strain, state.free_at(conn, &shapes));
        at.push((carried, corner_weights(ty, &shapes), g, w * det));
    }
    if is_shared(ty, &law.d) {
        // One change of volume, without the free strain.
        let volume: f64 = at.iter().map(|p| p.3).sum();
        let sum: f64 = at.iter().map(|p| p.3 * (p.0[0] + p.0[1] + p.0[2])).sum();
        at.iter_mut()
            .for_each(|p| with_growth(&mut p.0, sum / volume));
    }
    for (carried, l, g, volume) in at {
        let s = stress(&law.d, law.carrying(carried, &l));
        for (row, a) in out.chunks_exact_mut(conn.len()).zip(&g) {
            let along = s.map(|row| (0..3).map(|j| row[j] * a[j]).sum::<f64>());
            for (out, b) in row.iter_mut().zip(&g) {
                *out += volume * (0..3).map(|i| along[i] * b[i]).sum::<f64>();
            }
        }
    }
    Ok(out)
}

/// `strain` less `free` in every direction.
fn without(mut strain: [f64; 6], free: f64) -> [f64; 6] {
    strain[..3].iter_mut().for_each(|e| *e -= free);
    strain
}

/// The stress of a strain, as a matrix.
fn stress(d: &[[f64; 6]; 6], strain: [f64; 6]) -> [[f64; 3]; 3] {
    let s = d.map(|row| row.iter().zip(strain).map(|(d, e)| d * e).sum::<f64>());
    [[s[0], s[5], s[4]], [s[5], s[1], s[3]], [s[4], s[3], s[2]]]
}

/// The largest strain in the middle of the elements: about how far the state
/// is from one that small motions can describe.
pub fn largest_strain(mesh: &Mesh, state: &Prestress) -> Result<f64, FeError> {
    // Without a strain of its own a law takes nothing off.
    largest_carrying(mesh, &Laws::Even([[0.0; 6]; 6]), state)
}

/// The same without the strain the body takes by its law.
pub(crate) fn largest_carrying(
    mesh: &Mesh,
    laws: &Laws,
    state: &Prestress,
) -> Result<f64, FeError> {
    if !state.fits(mesh.nodes.len()) {
        return Err(FeError::BadReference);
    }
    let block = solids(mesh)?;
    let mut out = 0.0f64;
    for (e, ty, conn) in block.all() {
        let bad = || FeError::BadElement(e);
        let law = laws.of(mesh, e);
        let (shapes, g, _) = gradients(ty, &mesh.nodes, conn, centre(ty)).ok_or_else(bad)?;
        // What bends inside a brick has no slope in its middle.
        let mut strain = [0.0; 6];
        for (g, n) in g.iter().zip(conn) {
            let at = 3 * *n as usize;
            let u = &state.displacement[at..at + 3];
            add_strain(&mut strain, *g, [u[0], u[1], u[2]]);
        }
        let carried = without(strain, state.free_at(conn, &shapes));
        let own = law.carrying(carried, &corner_weights(ty, &shapes));
        let most = kangal_field::largest(own.iter().map(|x| x.abs()));
        if most.is_nan() {
            return Err(FeError::BadElement(e));
        }
        out = out.max(most);
    }
    Ok(out)
}
