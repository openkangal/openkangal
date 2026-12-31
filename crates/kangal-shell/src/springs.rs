// SPDX-License-Identifier: AGPL-3.0-or-later
//! Springs between the ground and places of the material: beds a part lies on.

use crate::model::{Model, Place, ShellError};
use glam::{DMat3, DVec3};

/// Holds a place that moves with some points, each with its share.
#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    pub of: Vec<(u32, f64)>,
    /// From the mean of the points to the place, turning with them.
    pub arm: DVec3,
    /// Force per displacement; symmetric.
    pub stiffness: DMat3,
}

impl Spring {
    pub(crate) fn places(&self) -> impl Iterator<Item = Place> + '_ {
        self.of.iter().map(|(p, _)| Place::Point(*p))
    }

    /// How far the place moves along an axis, as a row over its unknowns.
    fn row(&self, axis: DVec3) -> Vec<f64> {
        let turn = self.arm.cross(axis);
        let one = |(_, by): &(u32, f64)| [axis * *by, turn * *by];
        let all = self.of.iter().flat_map(one);
        all.flat_map(|v| v.to_array()).collect()
    }

    /// Row after row over the unknowns of its points.
    pub(crate) fn matrix(&self) -> Vec<f64> {
        let rows = DVec3::AXES.map(|axis| self.row(axis));
        let n = 6 * self.of.len();
        let mut out = vec![0.0; n * n];
        for (i, a) in rows.iter().enumerate() {
            for (j, b) in rows.iter().enumerate() {
                let k = self.stiffness.col(j)[i];
                for (out, a) in out.chunks_exact_mut(n).zip(a) {
                    out.iter_mut().zip(b).for_each(|(o, b)| *o += k * a * b);
                }
            }
        }
        out
    }

    /// Where it holds the model.
    pub fn at(&self, model: &Model) -> Result<DVec3, ShellError> {
        let add = |sum: DVec3, (p, by): &(u32, f64)| -> Result<DVec3, ShellError> {
            Ok(sum + model.at(Place::Point(*p))? * *by)
        };
        self.of.iter().try_fold(self.arm, add)
    }

    /// The force it puts on the model for values of the whole model.
    pub(crate) fn force(&self, values: &[f64]) -> DVec3 {
        let mut moved = DVec3::ZERO;
        for (p, by) in &self.of {
            let own = &values[6 * *p as usize..6 * *p as usize + 6];
            let (u, turn) = (DVec3::from_slice(&own[..3]), DVec3::from_slice(&own[3..]));
            moved += (u + turn.cross(self.arm)) * *by;
        }
        -(self.stiffness * moved)
    }
}
