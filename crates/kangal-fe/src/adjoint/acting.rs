// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads whose change with the shape is followed: what they are where
//! the nodes stand, not the forces they gave there.

use crate::conditions::fitted::{at_corners, corner_weights, even, AtCorners};
use crate::conditions::quadrature::VolumePoint;
use crate::conditions::thermal::Temperatures;
use crate::conditions::vector::M3;
use crate::conditions::{ConditionError, Side};
use kangal_field::{ElementType, Mesh};

/// Everything that acts on a body.
#[derive(Clone, Debug, Default)]
pub struct Acting {
    pub faces: Vec<FaceLoad>,
    pub body: BodyField,
    pub warming: Warming,
}

/// The pressure in the body if its warming were held back everywhere, MPa:
/// `E / (1 - 2 nu)` times the strain it wants to take. It goes with the
/// material: moving a node takes it along.
#[derive(Clone, Debug, Default)]
pub struct Warming {
    pub even: f64,
    /// On top of it at each node, fitted in each element as the loads of the
    /// solution are; empty: none.
    pub at_nodes: Vec<f64>,
    /// On top of both the stress `xx yy zz yz xz xy` that holds back the free
    /// strain of a material with axes, the same everywhere.
    pub by_axes: [f64; 6],
}

impl Warming {
    /// The stress `s` less that of the warming: `warm` from all sides and
    /// [`Self::by_axes`].
    pub(super) fn taken_from(&self, s: &mut M3, warm: f64) {
        const AT: [[usize; 3]; 3] = [[0, 5, 4], [5, 1, 3], [4, 3, 2]];
        for (i, row) in s.iter_mut().enumerate() {
            row[i] -= warm;
            for (v, k) in row.iter_mut().zip(AT[i]) {
                *v -= self.by_axes[k];
            }
        }
    }

    pub(super) fn check(&self, mesh: &Mesh) -> Result<(), ConditionError> {
        let (expected, got) = (mesh.nodes.len(), self.at_nodes.len());
        if got != 0 && got != expected {
            return Err(ConditionError::WrongLength { expected, got });
        }
        Ok(())
    }

    /// At the corners of element `e`.
    pub(super) fn of(&self, mesh: &Mesh, e: usize) -> AtCorners {
        if self.at_nodes.is_empty() {
            return even(self.even);
        }
        let uneven = Temperatures {
            at_nodes: &self.at_nodes,
            reference: 0.0,
        };
        uneven.rise(mesh, e).map(|v| v + self.even)
    }
}

/// The value at a point of what [`Warming::of`] gave.
pub(super) fn warm_at(corners: &AtCorners, ty: ElementType, p: &VolumePoint) -> f64 {
    at_corners(corners, &corner_weights(ty, &p.n))
}

/// A load on faces that goes with them when they move.
#[derive(Clone, Debug)]
pub struct FaceLoad {
    pub sides: Vec<Side>,
    pub push: Push,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    /// Against the outward normal, MPa.
    Pressure(f64),
    /// The same given by its sum over the faces, N: it stays that when they
    /// grow.
    Total(f64),
    /// A force, N, even over the area.
    Force([f64; 3]),
    /// A liquid at rest: `weight` N/mm³ for each mm below `surface` along
    /// the unit vector `down`.
    Liquid {
        surface: [f64; 3],
        down: [f64; 3],
        weight: f64,
    },
}

/// Force on the volume that changes evenly with the place, `slope x + at`,
/// N/mm³: weight, acceleration, rotation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyField {
    pub slope: [[f64; 3]; 3],
    /// At the origin.
    pub at: [f64; 3],
}

impl BodyField {
    /// The field with these values at the origin and one mm along each axis.
    pub fn of(field: impl Fn([f64; 3]) -> [f64; 3]) -> BodyField {
        let at = field([0.0; 3]);
        let along = [0, 1, 2].map(|k| {
            let mut unit = [0.0; 3];
            unit[k] = 1.0;
            field(unit)
        });
        BodyField {
            slope: [0, 1, 2].map(|i| [0, 1, 2].map(|k| along[k][i] - at[i])),
            at,
        }
    }

    pub fn add(&mut self, other: BodyField) {
        for i in 0..3 {
            self.at[i] += other.at[i];
            for k in 0..3 {
                self.slope[i][k] += other.slope[i][k];
            }
        }
    }

    pub(super) fn value(&self, x: [f64; 3]) -> [f64; 3] {
        let row = |i: usize| (0..3).map(|k| self.slope[i][k] * x[k]).sum::<f64>();
        [0, 1, 2].map(|i| self.at[i] + row(i))
    }

    /// How `w · value` changes with the place.
    pub(super) fn along(&self, w: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| (0..3).map(|i| self.slope[i][k] * w[i]).sum())
    }

    pub(super) fn is_none(&self) -> bool {
        *self == BodyField::default()
    }
}
