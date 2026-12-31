// SPDX-License-Identifier: AGPL-3.0-or-later
//! The energy a displacement keeps in an elastic body. Exact for elements
//! with straight edges, whose strain is linear at most.

use crate::conditions::fitted::linear_at;
use crate::directions::Laws;
use crate::element::{node_strains, solid_of, strains_at};
use crate::elements::{solids, Points};
use crate::{FeError, Material};
use kangal_field::Mesh;

/// The strain energy of `u`, three numbers per node.
pub fn strain_energy(mesh: &Mesh, material: Material, u: &[f64]) -> Result<f64, FeError> {
    energy(mesh, &Laws::Even(material.d_matrix()), u)
}

/// The same with the `laws` of the elements: of the strain that carries stress.
pub(crate) fn energy(mesh: &Mesh, laws: &Laws, u: &[f64]) -> Result<f64, FeError> {
    let block = solids(mesh)?;
    if u.len() != 3 * mesh.nodes.len() {
        return Err(FeError::BadReference);
    }
    let points = Points::of(mesh);
    let mut out = 0.0;
    for (e, ty, conn) in block.all() {
        let law = laws.of(mesh, e);
        let work = |a: &[f64; 6], b: &[f64; 6]| -> f64 {
            let row = |i: usize| (0..6).map(|j| law.d[i][j] * b[j]).sum::<f64>();
            (0..6).map(|i| a[i] * row(i)).sum()
        };
        if !ty.is_tet() {
            // At the points of the stiffness, so it is the half of `u·K u`.
            let rule = points.rule(e, ty);
            let places: Vec<_> = rule.iter().map(|(p, _)| *p).collect();
            let strains = strains_at(ty, &mesh.nodes, conn, &law.d, u, &places);
            let strains = strains.ok_or(FeError::BadElement(e))?;
            let solid = solid_of(ty, &mesh.nodes, conn);
            for ((p, w), strain) in rule.into_iter().zip(strains) {
                let own = law.carrying(strain, &linear_at(ty, p));
                out += 0.5 * w * solid.det(p) * work(&own, &own);
            }
            continue;
        }
        let strains = node_strains(ty, &mesh.nodes, conn, &law.d, u);
        let strains = strains.ok_or(FeError::BadElement(e))?;
        let corners: [[f64; 6]; 4] = std::array::from_fn(|a| law.carrying_at_node(strains[a], a));
        let mut sum = [0.0; 6];
        for c in &corners {
            sum.iter_mut().zip(c).for_each(|(s, c)| *s += c);
        }
        // The mean of the product of two linear functions over a tetrahedron.
        let mean = (work(&sum, &sum) + corners.iter().map(|c| work(c, c)).sum::<f64>()) / 20.0;
        let volume = mesh.tet_volume([conn[0], conn[1], conn[2], conn[3]]).abs();
        out += 0.5 * volume * mean;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{solve, Problem};
    use kangal_field::generate::{box_tet4, linspace};

    /// The energy is half the work of the loads.
    #[test]
    fn is_half_the_work_of_the_loads() {
        let line = |l: f64, n: usize| linspace(0.0, l, n);
        let mut mesh = box_tet4(&line(20.0, 4), &line(4.0, 1), &line(3.0, 1)).to_tet10();
        let end = mesh.node_sets["x1"].clone();
        let mut problem = Problem::new(Material {
            e: 210_000.0,
            nu: 0.3,
        });
        problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
        let force = [3.0, 0.0, -10.0];
        problem
            .loads
            .extend(end.iter().map(|&node| crate::Load::Nodal { node, force }));
        mesh.side_sets.clear();
        let u = solve(&mesh, &problem).unwrap().displacement;
        let work: f64 = (end.iter())
            .map(|&n| {
                (0..3)
                    .map(|k| force[k] * u[3 * n as usize + k])
                    .sum::<f64>()
            })
            .sum();
        let energy = strain_energy(&mesh, problem.material, &u).unwrap();
        assert!(
            (energy / (0.5 * work) - 1.0).abs() < 1e-8,
            "{energy} {work}"
        );
    }
}
