// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stresses in the middle of the voxels.

use super::solve::{Displacements, Solver};
use super::stiffness::{strain_rows, stress_rows, von_mises, Matrix6};
use kangal_voxel::threads;

/// The stress of the material in every voxel, MPa, in the order `xx, yy,
/// zz, yz, zx, xy`.
#[derive(Clone, Debug, PartialEq)]
pub struct Stresses {
    pub values: Vec<[f32; 6]>,
}

impl Solver {
    /// The stress in every voxel that `of` gives a material for: that of
    /// the material itself, also where a voxel is only partly full.
    pub fn stresses(
        &self,
        u: &Displacements,
        of: impl Fn(usize) -> Option<Matrix6> + Sync,
    ) -> Stresses {
        let rows = strain_rows([0.0; 3]);
        let cell = self.frame().cell;
        let [nx, ny, _] = self.frame().dims;
        let mut values = vec![[0f32; 6]; self.frame().len()];
        threads::pieces(&mut values, nx * ny, |k, layer| {
            for (n, out) in layer.iter_mut().enumerate() {
                let e = n + k * nx * ny;
                if let Some(d) = of(e) {
                    let u = self.corners(u, e);
                    for (o, row) in out.iter_mut().zip(stress_rows(&d, &rows)) {
                        let s: f64 = row.iter().zip(&u).map(|(b, u)| b * u).sum();
                        *o = (s / cell) as f32;
                    }
                }
            }
        });
        Stresses { values }
    }
}

impl Stresses {
    /// The stress of von Mises in every voxel.
    pub fn von_mises(&self) -> Vec<f32> {
        let one = |s: &[f32; 6]| von_mises(s.map(f64::from)) as f32;
        self.values.iter().map(one).collect()
    }
}

/// The principal stresses, largest first (the roots of the characteristic
/// polynomial by the cosine formula).
pub fn principal(s: [f64; 6]) -> [f64; 3] {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    let d = [s[0] - mean, s[1] - mean, s[2] - mean];
    let shear = s[3] * s[3] + s[4] * s[4] + s[5] * s[5];
    let size = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + 2.0 * shear) / 6.0).sqrt();
    if size == 0.0 {
        return [mean; 3];
    }
    let determinant = d[0] * (d[1] * d[2] - s[3] * s[3]) - s[5] * (s[5] * d[2] - s[3] * s[4])
        + s[4] * (s[5] * s[3] - d[1] * s[4]);
    let turn = (determinant / (2.0 * size.powi(3))).clamp(-1.0, 1.0).acos() / 3.0;
    let third = 2.0 * std::f64::consts::PI / 3.0;
    let at = |turn: f64| mean + 2.0 * size * turn.cos();
    [at(turn), at(turn - third), at(turn + third)]
}
