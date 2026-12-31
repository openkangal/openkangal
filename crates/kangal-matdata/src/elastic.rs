// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear elasticity, isotropic and orthotropic, as a 6x6 stiffness
//! (docs/design/material-data.md).

use crate::error::DataError;
use crate::unit::Dimension;
use crate::value::Value;
use serde::{Deserialize, Serialize};

/// A 6x6 matrix in the order `xx yy zz yz xz xy`.
pub type Matrix6 = [[f64; 6]; 6];

/// Below this determinant (of the compliance scaled to a unit diagonal) the
/// stiffness is so close to singular that no number from it can be trusted.
const MIN_DETERMINANT: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Elasticity {
    Isotropic { young: Value, poisson: Value },
    Orthotropic(Box<Orthotropic>),
}

/// The nine constants along the material axes.
///
/// `poisson` holds νij, the contraction along j under a pull along i:
/// `νij = -εj / εi`. The other three follow from `νji = νij Ej / Ei`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orthotropic {
    /// Ex, Ey, Ez.
    pub young: [Value; 3],
    /// νyz, νxz, νxy.
    pub poisson: [Value; 3],
    /// Gyz, Gxz, Gxy.
    pub shear: [Value; 3],
}

fn three(
    v: &[Value; 3],
    f: impl Fn(&Value) -> Result<f64, DataError>,
) -> Result<[f64; 3], DataError> {
    Ok([f(&v[0])?, f(&v[1])?, f(&v[2])?])
}

impl Elasticity {
    pub fn is_isotropic(&self) -> bool {
        matches!(self, Elasticity::Isotropic { .. })
    }

    /// Young's modulus (MPa) and Poisson's ratio at `t` kelvin.
    pub fn isotropic_at(&self, t: f64) -> Result<(f64, f64), DataError> {
        let Elasticity::Isotropic { young, poisson } = self else {
            return Err(DataError::NeedsIsotropic);
        };
        let e = young.positive_at(t, Dimension::Stress)?;
        let nu = poisson.at(t, Dimension::Ratio)?;
        if nu > -1.0 && nu < 0.5 {
            Ok((e, nu))
        } else {
            Err(DataError::PoissonRange(nu))
        }
    }

    /// The stiffness (MPa) along the material axes at `t` kelvin:
    /// stress = D · strain, with engineering shear strain. Always positive
    /// definite, else refused.
    pub fn stiffness_at(&self, t: f64) -> Result<Matrix6, DataError> {
        match self {
            Elasticity::Isotropic { .. } => {
                let (e, nu) = self.isotropic_at(t)?;
                let g = e / (2.0 * (1.0 + nu));
                stiffness([e; 3], [nu; 3], [g; 3])
            }
            Elasticity::Orthotropic(o) => stiffness(
                three(&o.young, |v| v.positive_at(t, Dimension::Stress))?,
                three(&o.poisson, |v| v.at(t, Dimension::Ratio))?,
                three(&o.shear, |v| v.positive_at(t, Dimension::Stress))?,
            ),
        }
    }

    /// Every value given.
    pub fn values(&self) -> Vec<&Value> {
        match self {
            Elasticity::Isotropic { young, poisson } => vec![young, poisson],
            Elasticity::Orthotropic(o) => {
                o.young.iter().chain(&o.poisson).chain(&o.shear).collect()
            }
        }
    }

    pub fn values_mut(&mut self) -> Vec<&mut Value> {
        match self {
            Elasticity::Isotropic { young, poisson } => vec![young, poisson],
            Elasticity::Orthotropic(o) => o
                .young
                .iter_mut()
                .chain(&mut o.poisson)
                .chain(&mut o.shear)
                .collect(),
        }
    }
}

/// Inverts the compliance of `e` (x, y, z), `nu` and `g` (yz, xz, xy).
fn stiffness(e: [f64; 3], nu: [f64; 3], g: [f64; 3]) -> Result<Matrix6, DataError> {
    // The compliance of the normal strains, scaled by the roots of the moduli
    // so that its diagonal is one: S = d R d with d = 1/sqrt(E).
    let root = e.map(f64::sqrt);
    let yz = -nu[0] * root[2] / root[1];
    let xz = -nu[1] * root[2] / root[0];
    let xy = -nu[2] * root[1] / root[0];
    let det = 1.0 - yz * yz - xz * xz - xy * xy + 2.0 * yz * xz * xy;
    let minors = [1.0 - yz * yz, 1.0 - xz * xz, 1.0 - xy * xy];
    // Not written as `det <= MIN`: a NaN must be refused too.
    let definite = det > MIN_DETERMINANT && minors.iter().all(|&m| m > MIN_DETERMINANT);
    if !definite {
        return Err(DataError::NotPositiveDefinite);
    }
    let off = [
        [minors[0], xz * yz - xy, xy * yz - xz],
        [xz * yz - xy, minors[1], xy * xz - yz],
        [xy * yz - xz, xy * xz - yz, minors[2]],
    ];
    let mut d = [[0.0; 6]; 6];
    for i in 0..3 {
        for j in 0..3 {
            d[i][j] = off[i][j] * root[i] * root[j] / det;
        }
        d[i + 3][i + 3] = g[i];
    }
    Ok(d)
}
