// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a ceramic as data sheets give them, turned round to those of the
//! equations (T. G. Zielinski, Fundamentals of Piezoelectricity).

use crate::error::CoupledError;
use crate::tensor::{inverse, is_positive, Six, Tensor};
use kangal_field::vec3::V3;

/// Of a ceramic poled along its own third axis and alike across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ceramic {
    /// 1/MPa in a steady field: 11, 12, 13, 33, 55.
    pub compliance: [f64; 5],
    /// mm/V: 31, 33, 15.
    pub charge: [f64; 3],
    /// N/V², free to strain: across and along the axis.
    pub permittivity: [f64; 2],
}

/// `T = c S - eᵀ E`, `D = e S + eps E`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constants {
    /// MPa, in a steady field.
    pub stiffness: Tensor,
    /// N/(V·mm), by rows of the field.
    pub piezo: [Six; 3],
    /// N/V², held from straining.
    pub permittivity: V3,
}

impl Ceramic {
    pub fn constants(&self) -> Result<Constants, CoupledError> {
        let [s11, s12, s13, s33, s55] = self.compliance;
        let [d31, d33, d15] = self.charge;
        let mut s = [[0.0; 6]; 6];
        s[0][0] = s11;
        s[1][1] = s11;
        s[0][1] = s12;
        s[1][0] = s12;
        for i in 0..2 {
            s[i][2] = s13;
            s[2][i] = s13;
        }
        s[2][2] = s33;
        s[3][3] = s55;
        s[4][4] = s55;
        s[5][5] = 2.0 * (s11 - s12);
        let bad = |what: &str| CoupledError::bad(format!("the values of the ceramic: {what}"));
        if !is_positive(&s) {
            return Err(bad(
                "its compliances let it give way without a load; look for a sign or a mixed-up \
                 number",
            ));
        }
        let c = inverse(&s).ok_or_else(|| bad("its compliances have no stiffness"))?;
        let d = [
            [0.0, 0.0, 0.0, 0.0, d15, 0.0],
            [0.0, 0.0, 0.0, d15, 0.0, 0.0],
            [d31, d31, d33, 0.0, 0.0, 0.0],
        ];
        let e = d.map(|d| {
            let mut out = [0.0; 6];
            for (j, out) in out.iter_mut().enumerate() {
                *out = (0..6).map(|k| d[k] * c[k][j]).sum();
            }
            out
        });
        let [across, along] = self.permittivity;
        let free = [across, across, along];
        let permittivity = [0, 1, 2].map(|k| {
            let less: f64 = (0..6).map(|j| e[k][j] * d[k][j]).sum();
            free[k] - less
        });
        if !permittivity.iter().all(|p| *p > 0.0 && p.is_finite()) {
            return Err(bad(
                "its charge constants are too large for its permittivity, which has to be that of \
                 a ceramic free to strain",
            ));
        }
        Ok(Constants {
            stiffness: c,
            piezo: e,
            permittivity,
        })
    }
}
