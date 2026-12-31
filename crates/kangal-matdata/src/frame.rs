// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material directions of a body and the turning of tensors into the axes
//! of the model (docs/design/material-data.md).

use crate::elastic::Matrix6;
use crate::error::DataError;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// The index pairs of the order `xx yy zz yz xz xy`.
const PAIRS: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)];

/// How far from perpendicular unit axes a stored frame may be.
const TOLERANCE: f64 = 1e-9;

/// The material axes x, y, z as unit vectors of the model. For wood: along the
/// grain, radial, tangential.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub z: [f64; 3],
}

impl Frame {
    /// The axes of the model.
    pub const MODEL: Frame = Frame {
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
        z: [0.0, 0.0, 1.0],
    };

    /// Material x along `x`, material y in the plane of `x` and `y_side`, on
    /// the side of `y_side`.
    pub fn new(x: [f64; 3], y_side: [f64; 3]) -> Result<Frame, DataError> {
        let unit = |v: DVec3| v.try_normalize().ok_or(DataError::BadFrame);
        let x = unit(DVec3::from_array(x))?;
        let side = unit(DVec3::from_array(y_side))?;
        let z = x.cross(side);
        if z.length() < 1e-6 {
            return Err(DataError::BadFrame);
        }
        let z = unit(z)?;
        Ok(Frame {
            x: x.to_array(),
            y: z.cross(x).to_array(),
            z: z.to_array(),
        })
    }

    /// Perpendicular unit axes, right-handed?
    pub fn check(&self) -> Result<(), DataError> {
        let [x, y, z] = [self.x, self.y, self.z].map(DVec3::from_array);
        let ok = (x.length() - 1.0).abs() < TOLERANCE
            && (y.length() - 1.0).abs() < TOLERANCE
            && x.dot(y).abs() < TOLERANCE
            && (x.cross(y) - z).length() < TOLERANCE;
        if ok {
            Ok(())
        } else {
            Err(DataError::BadFrame)
        }
    }

    /// Row i, column k: component i of material axis k.
    fn rotation(&self) -> [[f64; 3]; 3] {
        [0, 1, 2].map(|i| [self.x[i], self.y[i], self.z[i]])
    }

    /// A stiffness given along the material axes, in the axes of the model.
    pub fn turn_stiffness(&self, d: &Matrix6) -> Matrix6 {
        // Stress turns by M (model = M · material). The strain energy stays,
        // so the stiffness turns by M D Mᵀ.
        let r = self.rotation();
        let m: Matrix6 = PAIRS.map(|(i, j)| {
            PAIRS.map(|(k, l)| {
                if k == l {
                    r[i][k] * r[j][k]
                } else {
                    r[i][k] * r[j][l] + r[i][l] * r[j][k]
                }
            })
        });
        let mut out = [[0.0; 6]; 6];
        for (a, row) in out.iter_mut().enumerate() {
            for (b, cell) in row.iter_mut().enumerate() {
                for p in 0..6 {
                    for q in 0..6 {
                        *cell += m[a][p] * d[p][q] * m[b][q];
                    }
                }
            }
        }
        out
    }

    /// A tensor with the principal values `v` along the material axes, as a
    /// 3x3 matrix in the axes of the model.
    pub fn turn_principal(&self, v: [f64; 3]) -> [[f64; 3]; 3] {
        let r = self.rotation();
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| r[i][k] * v[k] * r[j][k]).sum::<f64>()))
    }

    /// Strains `v` along the material axes, in the axes of the model and the
    /// order `xx yy zz yz xz xy` with engineering shear.
    pub fn turn_strain(&self, v: [f64; 3]) -> [f64; 6] {
        let e = self.turn_principal(v);
        PAIRS.map(|(i, j)| if i == j { e[i][i] } else { 2.0 * e[i][j] })
    }
}
