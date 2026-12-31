// SPDX-License-Identifier: AGPL-3.0-or-later
//! Symmetric tensors: principal values and directions, equivalent stresses.

use glam::{DMat3, DVec3};
use kangal_field::FieldKind;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::{ResultField, Shear};
use crate::model::Model;

/// Principal values, largest first, with their unit directions (right-handed).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Principal {
    pub values: [f64; 3],
    pub directions: [DVec3; 3],
}

/// The tensor of the components xx yy zz yz xz xy.
pub(crate) fn matrix(t: &[f64; 6], shear: Shear) -> DMat3 {
    let half = shear_factor(shear);
    let [xx, yy, zz, yz, xz, xy] = *t;
    let (yz, xz, xy) = (half * yz, half * xz, half * xy);
    DMat3::from_cols(
        DVec3::new(xx, xy, xz),
        DVec3::new(xy, yy, yz),
        DVec3::new(xz, yz, zz),
    )
}

/// The components of a tensor, shear stored as asked.
pub(crate) fn components(m: &DMat3, shear: Shear) -> [f64; 6] {
    let half = shear_factor(shear);
    [
        m.x_axis.x,
        m.y_axis.y,
        m.z_axis.z,
        m.z_axis.y / half,
        m.z_axis.x / half,
        m.y_axis.x / half,
    ]
}

fn shear_factor(shear: Shear) -> f64 {
    match shear {
        Shear::Tensor => 1.0,
        Shear::Engineering => 0.5,
    }
}

/// Principal values and directions of a tensor stored with `shear`.
pub fn principal(t: &[f64; 6], shear: Shear) -> Principal {
    // Jacobi rotations: each clears one shear component; a few rounds do.
    let mut a = matrix(t, shear).to_cols_array_2d();
    let mut v = DMat3::IDENTITY.to_cols_array_2d();
    for _ in 0..30 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off == 0.0 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let tan = theta.signum() / (theta.abs() + theta.hypot(1.0));
            let cos = 1.0 / tan.hypot(1.0);
            let sin = tan * cos;
            for row in &mut a {
                let (x, y) = (row[p], row[q]);
                row[p] = cos * x - sin * y;
                row[q] = sin * x + cos * y;
            }
            let (row_p, row_q) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| cos * row_p[k] - sin * row_q[k]);
            a[q] = std::array::from_fn(|k| sin * row_p[k] + cos * row_q[k]);
            a[p][q] = 0.0;
            a[q][p] = 0.0;
            // Column k of v, stored as v[k], is direction k.
            let (dir_p, dir_q) = (v[p], v[q]);
            v[p] = std::array::from_fn(|k| cos * dir_p[k] - sin * dir_q[k]);
            v[q] = std::array::from_fn(|k| sin * dir_p[k] + cos * dir_q[k]);
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    let first = DVec3::from(v[order[0]]);
    let second = DVec3::from(v[order[1]]);
    Principal {
        values: order.map(|i| a[i][i]),
        directions: [first, second, first.cross(second)],
    }
}

/// Von Mises equivalent of a stress.
pub fn von_mises(s: &[f64; 6]) -> f64 {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let normal = (xx - yy).powi(2) + (yy - zz).powi(2) + (zz - xx).powi(2);
    (0.5 * normal + 3.0 * (yz * yz + xz * xz + xy * xy)).sqrt()
}

/// Tresca equivalent of a stress: largest less smallest principal stress.
pub fn tresca(s: &[f64; 6]) -> f64 {
    let [first, _, third] = principal(s, Shear::Tensor).values;
    first - third
}

/// Principal values and directions at every entry of a tensor field.
pub fn principals(model: &Model, field: &ResultField) -> Result<Vec<Principal>, PostError> {
    field.check(model)?;
    if field.kind() != FieldKind::Tensor {
        return Err(PostError::Measure {
            field: field.name().into(),
            reason: "only a tensor has principal values",
        });
    }
    Ok((0..field.entry_count())
        .map(|i| principal(&field.entry(i), field.info().shear))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_values_and_directions_rebuild_the_tensor() {
        let cases = [
            [10.0, -4.0, 7.0, 3.0, -2.0, 5.0],
            [5.0, 5.0, 5.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, 0.0, 8.0],
            [1e-9, 2e6, -3e3, 1e-3, 4e5, 0.0],
            [0.0; 6],
        ];
        for t in cases {
            let p = principal(&t, Shear::Tensor);
            let scale = t.iter().fold(1.0, |m: f64, x| m.max(x.abs()));
            assert!(p.values[0] >= p.values[1] && p.values[1] >= p.values[2]);
            let q = DMat3::from_cols(p.directions[0], p.directions[1], p.directions[2]);
            assert!((q.determinant() - 1.0).abs() < 1e-12);
            let rebuilt = q * DMat3::from_diagonal(p.values.into()) * q.transpose();
            for (a, b) in components(&rebuilt, Shear::Tensor).iter().zip(t) {
                assert!((a - b).abs() < 1e-11 * scale);
            }
        }
    }

    #[test]
    fn known_states() {
        // Pure shear: principal values +-tau at 45 degrees.
        let shear = [0.0, 0.0, 0.0, 0.0, 0.0, 8.0];
        let p = principal(&shear, Shear::Tensor);
        assert!((p.values[0] - 8.0).abs() < 1e-12 && (p.values[2] + 8.0).abs() < 1e-12);
        assert!((p.directions[0].x.abs() - 0.5f64.sqrt()).abs() < 1e-12);
        assert!((tresca(&shear) - 16.0).abs() < 1e-12);
        assert!((von_mises(&shear) - 8.0 * 3f64.sqrt()).abs() < 1e-12);
        // The same numbers as strain: half the shear counts.
        let strain = principal(&shear, Shear::Engineering);
        assert!((strain.values[0] - 4.0).abs() < 1e-12);
        // Plane stress by Mohr's circle: centre 50, radius 50.
        let s = [80.0, 20.0, 0.0, 0.0, 0.0, 40.0];
        let p = principal(&s, Shear::Tensor).values;
        assert!((p[0] - 100.0).abs() < 1e-12 && p[1].abs() < 1e-12 && p[2].abs() < 1e-12);
    }
}
