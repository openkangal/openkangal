// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strains and stresses as six numbers, and the matrices between them.

use kangal_field::vec3::V3;

pub type Six = [f64; 6];
pub type Tensor = [Six; 6];

/// The places of the six in a 3 by 3 tensor.
pub(crate) const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)];

/// The stiffness of what is alike in every direction.
pub fn isotropic(young: f64, poisson: f64) -> Tensor {
    let shear = young / (2.0 * (1.0 + poisson));
    let volume = young * poisson / ((1.0 + poisson) * (1.0 - 2.0 * poisson));
    let mut out = [[0.0; 6]; 6];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = volume;
        }
        out[i][i] += 2.0 * shear;
        out[i + 3][i + 3] = shear;
    }
    out
}

pub(crate) fn times(a: &Tensor, x: &Six) -> Six {
    a.map(|row| row.iter().zip(x).map(|(a, x)| a * x).sum())
}

/// The six strains the slope of one function gives when it moves along each axis:
/// `B` of one node, by axes.
pub(crate) fn strains(g: V3) -> [Six; 3] {
    let [x, y, z] = g;
    [
        [x, 0.0, 0.0, 0.0, z, y],
        [0.0, y, 0.0, z, 0.0, x],
        [0.0, 0.0, z, y, x, 0.0],
    ]
}

/// The inverse of a small matrix by rows; `None` when it has none.
pub(crate) fn inverse<const N: usize>(a: &[[f64; N]; N]) -> Option<[[f64; N]; N]> {
    let mut a = *a;
    let mut out = [[0.0; N]; N];
    for (i, row) in out.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for k in 0..N {
        let best = (k..N).max_by(|i, j| a[*i][k].abs().total_cmp(&a[*j][k].abs()))?;
        a.swap(k, best);
        out.swap(k, best);
        let pivot = a[k][k];
        // Also ends here for NaN.
        if !(pivot.abs() > 0.0 && pivot.is_finite()) {
            return None;
        }
        for j in 0..N {
            a[k][j] /= pivot;
            out[k][j] /= pivot;
        }
        for i in (0..N).filter(|i| *i != k) {
            let f = a[i][k];
            for j in 0..N {
                a[i][j] -= f * a[k][j];
                out[i][j] -= f * out[k][j];
            }
        }
    }
    Some(out)
}

/// Is a symmetric matrix positive in every direction?
pub(crate) fn is_positive<const N: usize>(a: &[[f64; N]; N]) -> bool {
    let mut l = [[0.0; N]; N];
    for i in 0..N {
        for j in 0..=i {
            let sum: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            let rest = a[i][j] - sum;
            if i == j {
                if !(rest > 0.0 && rest.is_finite()) {
                    return false;
                }
                l[i][i] = rest.sqrt();
            } else {
                l[i][j] = rest / l[j][j];
            }
        }
    }
    true
}

/// The stress that all directions together make, as one number.
pub fn von_mises(s: &Six) -> f64 {
    let [x, y, z, yz, xz, xy] = *s;
    let straight = (x - y).powi(2) + (y - z).powi(2) + (z - x).powi(2);
    (0.5 * straight + 3.0 * (yz * yz + xz * xz + xy * xy)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stiffness_and_its_inverse() {
        let c = isotropic(210_000.0, 0.3);
        assert!(is_positive(&c));
        let s = inverse(&c).unwrap();
        assert!((s[0][0] * 210_000.0 - 1.0).abs() < 1e-12);
        assert!((s[0][1] * 210_000.0 + 0.3).abs() < 1e-12);
        assert!((s[3][3] * 210_000.0 - 2.6).abs() < 1e-12);
        assert!(!is_positive(&[[1.0, 2.0], [2.0, 1.0]]));
        assert!(inverse(&[[1.0, 2.0], [2.0, 4.0]]).is_none());
    }

    #[test]
    fn one_number_for_all_directions() {
        assert!((von_mises(&[5.0, 0.0, 0.0, 0.0, 0.0, 0.0]) - 5.0).abs() < 1e-12);
        assert!(von_mises(&[5.0, 5.0, 5.0, 0.0, 0.0, 0.0]) < 1e-12);
    }
}
