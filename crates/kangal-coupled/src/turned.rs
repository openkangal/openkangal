// SPDX-License-Identifier: AGPL-3.0-or-later
//! Matrices of a material brought from its own axes to those of the part.

use crate::tensor::{inverse, Six, Tensor, PAIRS};
use kangal_field::vec3::{cross, dot, norm, V3};

/// Own axes as columns: the third along `axis`; `None` without a direction.
pub(crate) fn axes_along(axis: V3) -> Option<[V3; 3]> {
    let size = norm(axis);
    if !(size > 0.0 && size.is_finite()) {
        return None;
    }
    let z = axis.map(|v| v / size);
    // What is least along it gives the first axis.
    let least = (0..3).min_by(|a, b| z[*a].abs().total_cmp(&z[*b].abs()))?;
    let mut x = [0.0; 3];
    x[least] = 1.0;
    let off = dot(x, z);
    let x: V3 = [0, 1, 2].map(|k| x[k] - off * z[k]);
    let size = norm(x);
    let x = x.map(|v| v / size);
    Some([x, cross(z, x), z])
}

/// The matrix that turns six strains from the own `axes` to the part's.
pub(crate) fn of_strain(axes: &[V3; 3]) -> Tensor {
    let mut out = [[0.0; 6]; 6];
    for (j, (p, q)) in PAIRS.into_iter().enumerate() {
        for (i, (a, b)) in PAIRS.into_iter().enumerate() {
            let both = axes[p][a] * axes[q][b];
            out[i][j] = match (p == q, a == b) {
                (true, true) => both,
                (true, false) => 2.0 * both,
                (false, true) => both,
                (false, false) => both + axes[q][a] * axes[p][b],
            };
        }
    }
    out
}

/// `Nᵀ a N`.
fn between(a: &Tensor, n: &Tensor) -> Tensor {
    let mut half = [[0.0; 6]; 6];
    let mut out = [[0.0; 6]; 6];
    for i in 0..6 {
        for j in 0..6 {
            half[i][j] = (0..6).map(|k| a[i][k] * n[k][j]).sum();
        }
    }
    for i in 0..6 {
        for j in 0..6 {
            out[i][j] = (0..6).map(|k| n[k][i] * half[k][j]).sum();
        }
    }
    out
}

/// Stiffness, piezo constants by the direction of the field, and permittivity in
/// the axes of the part.
pub(crate) fn turned(
    axes: &[V3; 3],
    stiffness: &Tensor,
    piezo: &[Six; 3],
    permittivity: V3,
) -> Option<(Tensor, [Six; 3], [V3; 3])> {
    let back = inverse(&of_strain(axes))?;
    let stiff = between(stiffness, &back);
    let own: [Six; 3] = piezo.map(|row| {
        let mut out = [0.0; 6];
        for (j, out) in out.iter_mut().enumerate() {
            *out = (0..6).map(|k| row[k] * back[k][j]).sum();
        }
        out
    });
    let mut e = [[0.0; 6]; 3];
    let mut eps = [[0.0; 3]; 3];
    for a in 0..3 {
        for (j, e) in e[a].iter_mut().enumerate() {
            *e = (0..3).map(|p| axes[p][a] * own[p][j]).sum();
        }
        for (b, eps) in eps[a].iter_mut().enumerate() {
            *eps = (0..3)
                .map(|p| axes[p][a] * permittivity[p] * axes[p][b])
                .sum();
        }
    }
    Some((stiff, e, eps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tensor::isotropic;

    #[test]
    fn what_is_alike_everywhere_stays_as_it_is() {
        let c = isotropic(1000.0, 0.25);
        let axes = axes_along([1.0, 2.0, -0.5]).unwrap();
        let (turned, _, eps) = turned(&axes, &c, &[[0.0; 6]; 3], [2.0; 3]).unwrap();
        for i in 0..6 {
            for j in 0..6 {
                assert!((turned[i][j] - c[i][j]).abs() < 1e-9);
            }
        }
        assert!((eps[0][0] - 2.0).abs() < 1e-12 && eps[0][1].abs() < 1e-12);
        assert!(axes_along([0.0; 3]).is_none());
    }

    #[test]
    fn a_strain_turns_with_its_axes() {
        // Own 3 along x: a strain along it is one along x.
        let axes = axes_along([1.0, 0.0, 0.0]).unwrap();
        let n = of_strain(&axes);
        assert!((n[0][2] - 1.0).abs() < 1e-12 && n[2][2].abs() < 1e-12);
    }
}
