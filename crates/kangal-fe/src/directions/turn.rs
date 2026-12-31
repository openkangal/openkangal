// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elastic constants and strains along own axes in the axes of the part
//! (docs/design/directions.md).

/// The pairs of the order `xx yy zz yz xz xy`.
const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)];

/// `d` (stress for a unit strain along `axes`, three unit vectors square to
/// each other) in the axes of the part. Stresses turn by `M`, and the energy
/// stays, so it is `M d Mᵀ`.
pub fn turned_stiffness(d: &[[f64; 6]; 6], axes: [[f64; 3]; 3]) -> [[f64; 6]; 6] {
    if axes == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        return *d;
    }
    // Part `i` of own axis `k`.
    let r = |i: usize, k: usize| axes[k][i];
    let m = PAIRS.map(|(i, j)| {
        PAIRS.map(|(k, l)| match k == l {
            true => r(i, k) * r(j, k),
            false => r(i, k) * r(j, l) + r(i, l) * r(j, k),
        })
    });
    let mut half = [[0.0; 6]; 6];
    let mut out = [[0.0; 6]; 6];
    for a in 0..6 {
        for q in 0..6 {
            half[a][q] = (0..6).map(|p| m[a][p] * d[p][q]).sum();
        }
    }
    for a in 0..6 {
        for b in 0..6 {
            out[a][b] = (0..6).map(|q| half[a][q] * m[b][q]).sum();
        }
    }
    out
}

/// Strains along `axes` without shear between them, in the axes of the part
/// with engineering shear strains.
pub fn turned_strain(own: [f64; 3], axes: [[f64; 3]; 3]) -> [f64; 6] {
    PAIRS.map(|(i, j)| {
        let part: f64 = (0..3).map(|k| axes[k][i] * own[k] * axes[k][j]).sum();
        match i == j {
            true => part,
            false => 2.0 * part,
        }
    })
}

/// A stress in the axes of the part along `axes`, same order.
pub fn stress_along(s: &[f64; 6], axes: [[f64; 3]; 3]) -> [f64; 6] {
    let full = [[s[0], s[5], s[4]], [s[5], s[1], s[3]], [s[4], s[3], s[2]]];
    PAIRS.map(|(k, l)| {
        let row = |i: usize| (0..3).map(|j| full[i][j] * axes[l][j]).sum::<f64>();
        (0..3).map(|i| axes[k][i] * row(i)).sum()
    })
}
