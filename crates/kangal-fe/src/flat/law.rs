// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elastic law of a body in a slice.

use super::{Slice, V4};
use crate::Material;

/// Stress for a unit strain, in the order `xx yy zz xy`, of a body that is the
/// same on both sides of the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatLaw([V4; 4]);

/// The parts of a slice among `xx yy zz yz xz xy`, and those out of its plane.
const OWN: [usize; 4] = [0, 1, 2, 5];
const OUT: [usize; 2] = [3, 4];

impl FlatLaw {
    /// `None` unless the matrix is symmetric and positive definite.
    pub fn new(d: [V4; 4]) -> Option<FlatLaw> {
        let mut l = [[0.0; 4]; 4];
        for i in 0..4 {
            for j in 0..=i {
                let even = (d[i][j] - d[j][i]).abs() <= 1e-9 * (d[i][i].abs() + d[j][j].abs());
                let rest = d[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>();
                if !even || !rest.is_finite() {
                    return None;
                }
                if i > j {
                    l[i][j] = rest / l[j][j];
                } else if rest > 1e-12 * d[i][i] {
                    l[i][i] = rest.sqrt();
                } else {
                    return None;
                }
            }
        }
        Some(FlatLaw(d))
    }

    /// `None` when the constants belong to no material.
    pub fn isotropic(material: Material) -> Option<FlatLaw> {
        FlatLaw::of_solid(&material.elastic().ok()?)
    }

    /// The law of a solid in the order `xx yy zz yz xz xy`, turned into the
    /// axes of the slice. `None` also when strains in the plane make shear
    /// across it: such a body is not the same on both sides.
    pub fn of_solid(d: &[[f64; 6]; 6]) -> Option<FlatLaw> {
        let scale = kangal_field::largest((0..6).map(|i| d[i][i].abs()));
        let coupled = OWN.iter().any(|&i| {
            let mut out = OUT.iter();
            out.any(|&j| d[i][j].abs() > 1e-9 * scale)
        });
        if coupled {
            return None;
        }
        FlatLaw::new(OWN.map(|i| OWN.map(|j| d[i][j])))
    }

    /// The matrix the slice is computed with. Without stress across, the
    /// strain there is taken out and its row is 0.
    pub(super) fn matrix(&self, slice: &Slice) -> [V4; 4] {
        let FlatLaw(d) = *self;
        if !matches!(slice, Slice::FlatStress { .. }) {
            return d;
        }
        let less = |i: usize, j: usize| d[i][j] - d[i][2] * d[2][j] / d[2][2];
        let mut out = [[0.0; 4]; 4];
        for i in [0, 1, 3] {
            for j in [0, 1, 3] {
                out[i][j] = less(i, j);
            }
        }
        out
    }

    /// The strain across that keeps the stress there at 0, for an elastic
    /// strain in the plane.
    pub(super) fn across(&self, strain: V4) -> f64 {
        let FlatLaw(d) = self;
        -[0, 1, 3].map(|j| d[2][j] * strain[j]).iter().sum::<f64>() / d[2][2]
    }
}

pub(super) fn times(d: &[V4; 4], strain: V4) -> V4 {
    [0, 1, 2, 3].map(|i| (0..4).map(|j| d[i][j] * strain[j]).sum())
}
