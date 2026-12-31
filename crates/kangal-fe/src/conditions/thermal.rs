// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thermal strain from node temperatures, as a load and as the correction
//! of the stresses. Design: `docs/design/fe-conditions.md`.
//!
//! An element can only follow a strain one degree below its displacements.
//! The temperature is therefore replaced in each element by its best fit of
//! that degree (`fitted.rs`). In a straight tetrahedron
//! this does not change the load, and it keeps the stress of the finer part
//! of the temperature, which is only an error of the mesh, out of the result.

use super::fitted::{at_corners, corner_weights, fitted, weights_at_node, AtCorners, CORNERS};
use super::quadrature::VolumeRule;
use super::{solids, ConditionError, LoadVector, PerElement};
use crate::directions::even_growth;
use crate::element::gathered_with;
use crate::volume::{corner_mean, is_shared, smooth_mean, Shared};
use crate::{element, FeError, Material, Stresses};
use kangal_field::{ElementType, Mesh, TET_EDGES};

/// Elastic constants and expansion of any linear material, in the axes of
/// the part and the order `xx yy zz yz xz xy`.
#[derive(Clone, Copy, Debug)]
pub struct ThermalMaterial {
    /// Stress for a unit strain, in MPa.
    pub stiffness: [[f64; 6]; 6],
    /// Free strain per K (engineering shear); the mean value between the
    /// reference temperature and the temperature of the part.
    pub expansion: [f64; 6],
}

impl ThermalMaterial {
    /// The same expansion (1/K) in every direction.
    pub fn isotropic(material: Material, expansion: f64) -> Self {
        ThermalMaterial {
            stiffness: material.d_matrix(),
            expansion: [expansion, expansion, expansion, 0.0, 0.0, 0.0],
        }
    }

    fn stress(&self, strain: [f64; 6]) -> [f64; 6] {
        self.stiffness
            .map(|row| row.iter().zip(strain).map(|(d, e)| d * e).sum())
    }

    /// The free strain at the corners of an element with the rise `rise`, by
    /// component, as far as the element can follow it.
    fn free(&self, ty: ElementType, rise: &AtCorners) -> [AtCorners; 6] {
        let mut out = self.expansion.map(|e| rise.map(|t| e * t));
        if is_shared(ty, &self.stiffness) {
            even_growth(&mut out);
        }
        out
    }

    fn check(&self) -> Result<(), ConditionError> {
        let mut values = self.stiffness.iter().flatten().chain(&self.expansion);
        if values.all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(ConditionError::BadValue("the material"))
        }
    }
}

/// Temperatures at the nodes and the temperature without strain, both in K
/// or both in °C.
#[derive(Clone, Copy, Debug)]
pub struct Temperatures<'a> {
    pub at_nodes: &'a [f64],
    pub reference: f64,
}

impl Temperatures<'_> {
    fn check(&self, mesh: &Mesh) -> Result<(), ConditionError> {
        if self.at_nodes.len() != mesh.nodes.len() {
            return Err(ConditionError::WrongLength {
                expected: mesh.nodes.len(),
                got: self.at_nodes.len(),
            });
        }
        if !self.reference.is_finite() || !self.at_nodes.iter().all(|t| t.is_finite()) {
            return Err(ConditionError::BadValue("a temperature"));
        }
        Ok(())
    }

    /// The fitted rise above the reference at the corners of element `e`.
    pub(crate) fn rise(&self, mesh: &Mesh, e: usize) -> AtCorners {
        fitted(mesh, e, |n| self.at_nodes[n as usize] - self.reference)
    }
}

/// The fit in a tetrahedron of the values `rise` at its nodes.
pub(crate) fn rise_of_tet(ty: ElementType, rise: &dyn Fn(usize) -> f64) -> [f64; 4] {
    if ty != ElementType::Tet10 {
        return [(0..4).map(rise).sum::<f64>() / 4.0; 4];
    }
    // Least squares over the straight element. `moment` is ∫ L_i T / V;
    // the matrix ∫ L_i L_j / V = (1 + δ_ij) / 20 has the inverse
    // 20 (δ_ij - 1/5).
    let mut moment = [0.0; 4];
    for (i, m) in moment.iter_mut().enumerate() {
        for a in 0..4 {
            // ∫ L_i N_a / V of a corner function N_a = L_a (2 L_a - 1).
            *m += rise(a) * if a == i { 0.0 } else { -1.0 / 60.0 };
        }
        for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
            // ... and of an edge function N = 4 L_a L_b.
            *m += rise(4 + k)
                * if a == i || b == i {
                    1.0 / 15.0
                } else {
                    1.0 / 30.0
                };
        }
    }
    let sum: f64 = moment.iter().sum();
    moment.map(|m| 20.0 * (m - sum / 5.0))
}

/// How much of the fitted rise at the barycentric coordinates `l` comes from
/// each node of a tetrahedron: [`Temperatures::rise`] read backwards.
pub(crate) fn rise_shares(ty: ElementType, l: AtCorners) -> [f64; 10] {
    let l = [l[0], l[1], l[2], l[3]];
    let mut out = [0.0; 10];
    if ty != ElementType::Tet10 {
        out[..4].fill(l.iter().sum::<f64>() / 4.0);
        return out;
    }
    let sum: f64 = l.iter().sum();
    // The inverse matrix is symmetric.
    let by_moment = l.map(|l| 20.0 * (l - sum / 5.0));
    for (i, m) in by_moment.iter().enumerate() {
        for (a, own) in out.iter_mut().enumerate().take(4) {
            *own += if a == i { 0.0 } else { -m / 60.0 };
        }
        for (own, &(a, b)) in out[4..].iter_mut().zip(&TET_EDGES) {
            *own += m / if a == i || b == i { 15.0 } else { 30.0 };
        }
    }
    out
}

/// The nodal forces that press the thermal strain into the part: with them
/// the displacements of a free part are those of its expansion. Their
/// resultant is zero.
pub fn thermal_load(
    mesh: &Mesh,
    material: PerElement<ThermalMaterial>,
    temperatures: Temperatures,
) -> Result<LoadVector, ConditionError> {
    let block = solids(mesh)?;
    material.check(block.len())?;
    temperatures.check(mesh)?;
    let rule = VolumeRule::of_stiffness(mesh);
    let mut out = LoadVector::zero(mesh);
    for (e, ty, conn) in block.all() {
        let m = material.at(e);
        m.check()?;
        let free = m.free(ty, &temperatures.rise(mesh, e));
        let shared = Shared::of(ty, &mesh.nodes, conn, &m.stiffness);
        rule.visit(mesh, e, |p| {
            let l = corner_weights(ty, &p.n);
            let s = m.stress(free.map(|own| at_corners(&own, &l) * p.dv));
            for (a, (&node, g)) in conn.iter().zip(p.gradient).enumerate() {
                out.push(node, gathered_with(shared.as_ref(), a, &g, &s));
            }
        })?;
    }
    out.checked("the thermal load")
}

/// Stress and total strain at the nodes of each element, not averaged: at
/// the border of two materials the stress may jump.
#[derive(Clone, Debug)]
pub struct ElementStresses {
    /// A value for each node of each element, element after element.
    pub stress: Vec<[f64; 6]>,
    pub strain: Vec<[f64; 6]>,
    /// Where the values of each element begin.
    pub first: Vec<usize>,
    /// Does the element share its change of volume (`volume.rs`)?
    shared: Vec<bool>,
}

impl ElementStresses {
    /// The mean of the elements at each node.
    pub fn averaged(&self, mesh: &Mesh) -> Result<Stresses, ConditionError> {
        let block = solids(mesh)?;
        let expected = block.node_count();
        if self.stress.len() != expected || self.strain.len() != expected {
            return Err(ConditionError::WrongLength {
                expected,
                got: self.stress.len(),
            });
        }
        let mut count = vec![0.0f64; mesh.nodes.len()];
        for n in block.nodes() {
            count[n as usize] += 1.0;
        }
        let mean = |values: &[[f64; 6]]| {
            let mut out = vec![[0.0; 6]; mesh.nodes.len()];
            for (n, v) in block.nodes().zip(values) {
                for (o, x) in out[n as usize].iter_mut().zip(v) {
                    *o += x / count[n as usize];
                }
            }
            out
        };
        let mut nodal = mean(&self.stress);
        let of = |(e, ty, _): (usize, ElementType, &[u32])| {
            let corners = &self.stress[self.first[e]..][..ty.corner_count()];
            (corner_mean(corners), self.shared[e])
        };
        let own: Vec<(f64, bool)> = block.all().map(of).collect();
        smooth_mean(mesh, &own, &mut nodal);
        Ok(Stresses {
            nodal,
            nodal_strain: mean(&self.strain),
        })
    }
}

/// The stresses of `displacement` (three values per node): elastic constants
/// times the strain, less the thermal strain when `temperatures` are given.
pub fn element_stresses(
    mesh: &Mesh,
    material: PerElement<ThermalMaterial>,
    temperatures: Option<Temperatures>,
    displacement: &[f64],
) -> Result<ElementStresses, ConditionError> {
    let block = solids(mesh)?;
    material.check(block.len())?;
    if let Some(t) = &temperatures {
        t.check(mesh)?;
    }
    if displacement.len() != 3 * mesh.nodes.len() {
        return Err(ConditionError::WrongLength {
            expected: 3 * mesh.nodes.len(),
            got: displacement.len(),
        });
    }
    let mut out = ElementStresses {
        stress: Vec::with_capacity(block.node_count()),
        strain: Vec::with_capacity(block.node_count()),
        first: Vec::with_capacity(block.len()),
        shared: Vec::with_capacity(block.len()),
    };
    for (e, ty, conn) in block.all() {
        let m = material.at(e);
        m.check()?;
        let strains = element::node_strains(ty, &mesh.nodes, conn, &m.stiffness, displacement)
            .ok_or(FeError::BadElement(e))?;
        let rise = temperatures.as_ref();
        let rise = rise.map_or([0.0; CORNERS], |t| t.rise(mesh, e));
        let free = m.free(ty, &rise);
        out.first.push(out.stress.len());
        out.shared.push(is_shared(ty, &m.stiffness));
        for (a, strain) in strains.into_iter().enumerate() {
            let l = weights_at_node(ty, a);
            let mut elastic = strain;
            for (x, free) in elastic.iter_mut().zip(&free) {
                *x -= at_corners(free, &l);
            }
            out.stress.push(m.stress(elastic));
            out.strain.push(strain);
        }
    }
    Ok(out)
}
