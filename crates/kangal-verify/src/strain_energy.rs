// SPDX-License-Identifier: AGPL-3.0-or-later
//! The strain energy of a solution, integrated from the displacements with
//! shape functions written here a second time: independent of the stiffness
//! matrix, so it can be held against the work of the loads.
//!
//! Only for straight-sided elements, where the four-point rule is exact.

use crate::VerifyError;
use glam::DVec3;
use kangal_field::{ElementType, Mesh, TET_EDGES};

/// `1/2` the integral of stress times strain, for Young's modulus `e` and
/// Poisson's ratio `nu`.
pub fn strain_energy(
    mesh: &Mesh,
    displacement: &[DVec3],
    e: f64,
    nu: f64,
) -> Result<f64, VerifyError> {
    let block = &mesh.blocks[0];
    if block.ty != ElementType::Tet10 {
        return Err(VerifyError::Geometry("the energy needs Tet10".into()));
    }
    let shear = e / (2.0 * (1.0 + nu));
    let lame = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    // The points of the rule of degree 2: one coordinate a, three b.
    let (a, b) = (0.585_410_196_624_968_5, 0.138_196_601_125_010_5);
    let mut total = 0.0;
    for i in 0..block.len() {
        let conn = block.element(i);
        let p: Vec<DVec3> = conn
            .iter()
            .map(|&n| DVec3::from(mesh.nodes[n as usize]))
            .collect();
        for (k, &(m, n)) in TET_EDGES.iter().enumerate() {
            if p[4 + k].distance(0.5 * (p[m] + p[n])) > 1e-9 {
                return Err(VerifyError::Geometry(format!("element {i} is curved")));
            }
        }
        let (u, v, w) = (p[1] - p[0], p[2] - p[0], p[3] - p[0]);
        let six = u.cross(v).dot(w);
        // The gradients of the four volume coordinates.
        let g1 = v.cross(w) / six;
        let g2 = w.cross(u) / six;
        let g3 = u.cross(v) / six;
        let g = [-(g1 + g2 + g3), g1, g2, g3];
        for point in 0..4 {
            let l: [f64; 4] = std::array::from_fn(|c| if c == point { a } else { b });
            // The displacement gradient: column j is the change along j.
            let mut grad = [[0.0; 3]; 3];
            let mut add = |node: usize, dn: DVec3| {
                let d = displacement[conn[node] as usize];
                for (r, row) in grad.iter_mut().enumerate() {
                    for (c, x) in row.iter_mut().enumerate() {
                        *x += d[r] * dn[c];
                    }
                }
            };
            for c in 0..4 {
                add(c, g[c] * (4.0 * l[c] - 1.0));
            }
            for (k, &(m, n)) in TET_EDGES.iter().enumerate() {
                add(4 + k, 4.0 * (g[n] * l[m] + g[m] * l[n]));
            }
            let trace = grad[0][0] + grad[1][1] + grad[2][2];
            let mut squares = 0.0;
            for r in 0..3 {
                for c in 0..3 {
                    squares += (0.5 * (grad[r][c] + grad[c][r])).powi(2);
                }
            }
            total += six / 24.0 * (0.5 * lame * trace * trace + shear * squares);
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_tet4, linspace};

    /// A box stretched along x with free sides holds `1/2 E strain² V`; one
    /// whose strain grows from 0 as `2 x` along x with held sides holds a
    /// third of the value at its end.
    #[test]
    fn the_energy_of_known_strains() {
        let x = linspace(0.0, 4.0, 2);
        let mesh = box_tet4(&x, &linspace(0.0, 2.0, 1), &linspace(0.0, 1.0, 1)).to_tet10();
        let field = |f: &dyn Fn(DVec3) -> DVec3| -> Vec<DVec3> {
            mesh.nodes.iter().map(|&p| f(DVec3::from(p))).collect()
        };
        let (e, nu, strain) = (210_000.0, 0.3, 1e-3);
        let bar = field(&|p| strain * DVec3::new(p.x, -nu * p.y, -nu * p.z));
        let got = strain_energy(&mesh, &bar, e, nu).unwrap();
        assert!((got / (0.5 * e * strain * strain * 8.0) - 1.0).abs() < 1e-12);

        let graded = field(&|p| DVec3::X * 1e-4 * p.x * p.x);
        let got = strain_energy(&mesh, &graded, e, nu).unwrap();
        let held = e * (1.0 - nu) / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let want = 0.5 * held * (8e-4f64).powi(2) * 8.0 / 3.0;
        assert!((got / want - 1.0).abs() < 1e-12, "{got} {want}");
    }
}
