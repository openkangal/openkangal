// SPDX-License-Identifier: AGPL-3.0-or-later
//! Axis systems, cartesian and cylindrical, in which components are read.

use glam::{DMat3, DVec3};
use kangal_field::FieldKind;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::{ResultField, Shear};
use crate::model::Model;
use crate::tensor::{components, matrix};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisKind {
    /// Components along x, y, z of the system.
    Cartesian,
    /// Components along the radius, the circumference and the axis z.
    Cylindrical,
}

/// An axis system: origin and right-handed unit axes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axes {
    kind: AxisKind,
    origin: DVec3,
    /// x, y, z as columns.
    directions: DMat3,
}

impl Axes {
    /// A system with the axis `z` (the cylinder axis) and `x` turned square to
    /// it. `x` is where the angle is zero.
    pub fn new(kind: AxisKind, origin: DVec3, z: DVec3, x: DVec3) -> Result<Axes, PostError> {
        let bad = PostError::Input("The axes need two directions that are not parallel");
        let (Some(z), Some(x)) = (z.try_normalize(), x.try_normalize()) else {
            return Err(bad);
        };
        let square = x - z * x.dot(z);
        if !origin.is_finite() || square.length() < 1e-9 {
            return Err(bad);
        }
        let x = square.normalize();
        Ok(Axes {
            kind,
            origin,
            directions: DMat3::from_cols(x, z.cross(x), z),
        })
    }

    /// The directions at a point, as columns, and whether they are free to
    /// choose there: on the cylinder axis the radius has no direction, and x of
    /// the system stands for it.
    pub fn at(&self, p: DVec3) -> (DMat3, bool) {
        if self.kind == AxisKind::Cartesian {
            return (self.directions, false);
        }
        let z = self.directions.z_axis;
        let arm = p - self.origin;
        let radius = arm - z * arm.dot(z);
        if radius.length() <= 1e-9 * (1.0 + arm.length()) {
            return (self.directions, true);
        }
        let r = radius.normalize();
        (DMat3::from_cols(r, z.cross(r), z), false)
    }

    /// Components at `p` in this system: x y z or r t z for a vector,
    /// xx yy zz yz xz xy or rr tt zz tz rz rt for a tensor.
    pub(crate) fn turn(
        &self,
        kind: FieldKind,
        shear: Shear,
        p: DVec3,
        value: &[f64; 6],
    ) -> [f64; 6] {
        let q = self.at(p).0;
        match kind {
            FieldKind::Scalar => *value,
            FieldKind::Vector => {
                let v = q.transpose() * DVec3::new(value[0], value[1], value[2]);
                [v.x, v.y, v.z, 0.0, 0.0, 0.0]
            }
            FieldKind::Tensor => components(&(q.transpose() * matrix(value, shear) * q), shear),
        }
    }
}

/// All components of a field in an axis system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxisValues {
    /// In the order of the field.
    pub data: Vec<f64>,
    /// Entries on the cylinder axis, where x of the system stood for the
    /// radius.
    pub on_axis: Vec<u32>,
}

/// The components of every entry of a vector or tensor field in `axes`. To
/// read between nodes use a [`crate::Measure`] with axes instead: it turns
/// the value after interpolation, which is exact.
pub fn in_axes(model: &Model, field: &ResultField, axes: &Axes) -> Result<AxisValues, PostError> {
    field.check(model)?;
    let mut out = AxisValues {
        data: Vec::with_capacity(field.data().len()),
        on_axis: Vec::new(),
    };
    for i in 0..field.entry_count() {
        let p = field.entry_point(model, i);
        if axes.at(p).1 {
            out.on_axis.push(i as u32);
        }
        let turned = axes.turn(field.kind(), field.info().shear, p, &field.entry(i));
        out.data
            .extend_from_slice(&turned[..field.kind().components()]);
    }
    Ok(out)
}
