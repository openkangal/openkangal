// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of a material and of one cube of it with eight nodes.
//!
//! Strains and stresses in the order `xx, yy, zz, yz, zx, xy`, shear strains
//! as angles. The displacement between the nodes is trilinear; two Gauss
//! points along each axis integrate it exactly (Zienkiewicz and Taylor, "The
//! Finite Element Method", chapter 8).

/// Rows of a material's stiffness, MPa.
pub type Matrix6 = [[f64; 6]; 6];

/// A square matrix over the 24 displacements of a cube: corner `a` has the
/// bits x, y, z of its place, displacement `3 a + c`.
pub type Matrix24 = [[f64; 24]; 24];

/// An isotropic material.
pub fn isotropic(young: f64, poisson: f64) -> Matrix6 {
    let shear = young / (2.0 * (1.0 + poisson));
    let lame = young * poisson / ((1.0 + poisson) * (1.0 - 2.0 * poisson));
    cubic(lame + 2.0 * shear, lame, shear)
}

/// A material with the same behaviour along x, y and z.
pub fn cubic(c11: f64, c12: f64, c44: f64) -> Matrix6 {
    let mut d = [[0.0; 6]; 6];
    for a in 0..3 {
        d[a][..3].fill(c12);
        d[a][a] = c11;
        d[a + 3][a + 3] = c44;
    }
    d
}

/// A sheet in the xy plane that is free of stress across it. It resists
/// nothing out of its plane: hold the displacements along z
/// ([`super::Model::hold_plane`]).
pub fn plane_stress(young: f64, poisson: f64) -> Matrix6 {
    let own = young / (1.0 - poisson * poisson);
    let mut d = [[0.0; 6]; 6];
    (d[0][0], d[1][1]) = (own, own);
    (d[0][1], d[1][0]) = (own * poisson, own * poisson);
    d[5][5] = young / (2.0 * (1.0 + poisson));
    d
}

/// Half the distance of the Gauss points on a unit side.
const GAUSS: f64 = 0.288_675_134_594_812_9;

/// Whether corner `a` lies at the high end of `axis`.
pub(crate) fn high(a: usize, axis: usize) -> bool {
    a >> axis & 1 == 1
}

/// The strains per displacement at `at`, in a cube of side 1 around 0.
pub(crate) fn strain_rows(at: [f64; 3]) -> [[f64; 24]; 6] {
    let mut b = [[0.0; 24]; 6];
    for a in 0..8 {
        let side = |axis: usize| if high(a, axis) { 1.0 } else { -1.0 };
        let shape = |axis: usize| 0.5 + side(axis) * at[axis];
        let slope = [
            side(0) * shape(1) * shape(2),
            shape(0) * side(1) * shape(2),
            shape(0) * shape(1) * side(2),
        ];
        for c in 0..3 {
            b[c][3 * a + c] = slope[c];
        }
        // yz, zx, xy: each is the sum of the two mixed slopes.
        for (row, (p, q)) in [(1, 2), (2, 0), (0, 1)].into_iter().enumerate() {
            b[3 + row][3 * a + p] = slope[q];
            b[3 + row][3 * a + q] = slope[p];
        }
    }
    b
}

fn gauss_points() -> impl Iterator<Item = [f64; 3]> {
    (0..8).map(|g| [0, 1, 2].map(|axis| if high(g, axis) { GAUSS } else { -GAUSS }))
}

/// The stiffness of a cube of side 1.
pub fn cube_stiffness(d: &Matrix6) -> Matrix24 {
    let mut k = [[0.0; 24]; 24];
    for at in gauss_points() {
        let b = strain_rows(at);
        let stress = stress_rows(d, &b);
        for r in 0..24 {
            for c in 0..24 {
                k[r][c] += (0..6).map(|s| b[s][r] * stress[s][c]).sum::<f64>() / 8.0;
            }
        }
    }
    k
}

/// The nodal forces that hold a cube of side 1 against each of the six unit
/// strains.
pub(crate) fn strain_forces(d: &Matrix6) -> [[f64; 24]; 6] {
    let mut f = [[0.0; 24]; 6];
    for at in gauss_points() {
        let stress = stress_rows(d, &strain_rows(at));
        for (s, row) in stress.iter().enumerate() {
            for (n, v) in row.iter().enumerate() {
                f[s][n] += v / 8.0;
            }
        }
    }
    f
}

/// `D B`.
pub(crate) fn stress_rows(d: &Matrix6, b: &[[f64; 24]; 6]) -> [[f64; 24]; 6] {
    let mut out = [[0.0; 24]; 6];
    for (out, d) in out.iter_mut().zip(d) {
        for (weight, row) in d.iter().zip(b) {
            for (o, v) in out.iter_mut().zip(row) {
                *o += weight * v;
            }
        }
    }
    out
}

/// The stress of von Mises.
pub fn von_mises(s: [f64; 6]) -> f64 {
    let normal = (s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2);
    let shear = s[3] * s[3] + s[4] * s[4] + s[5] * s[5];
    (0.5 * normal + 3.0 * shear).sqrt()
}
