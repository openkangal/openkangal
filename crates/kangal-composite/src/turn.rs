// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress, strain and stiffness in axes turned within the layer.
//!
//! `angle` leads from the axes of the laminate to those of the layer, in
//! radians.

use crate::matrix::Matrix3;

/// Strain (engineering shear) in the axes of the layer.
pub(crate) fn strain_to_layer([x, y, g]: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [
        c * c * x + s * s * y + s * c * g,
        s * s * x + c * c * y - s * c * g,
        2.0 * s * c * (y - x) + (c * c - s * s) * g,
    ]
}

/// Strain of the layer in the axes of the laminate.
pub(crate) fn strain_to_laminate(e: [f64; 3], angle: f64) -> [f64; 3] {
    strain_to_layer(e, -angle)
}

pub(crate) fn stress_to_layer([x, y, t]: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [
        c * c * x + s * s * y + 2.0 * s * c * t,
        s * s * x + c * c * y - 2.0 * s * c * t,
        s * c * (y - x) + (c * c - s * s) * t,
    ]
}

pub(crate) fn stress_to_laminate(s: [f64; 3], angle: f64) -> [f64; 3] {
    stress_to_layer(s, -angle)
}

/// The stiffness of a layer in the axes of the laminate: column after column
/// the stress of a unit strain.
pub(crate) fn stiffness_to_laminate(q: &Matrix3, angle: f64) -> Matrix3 {
    let mut out = [[0.0; 3]; 3];
    for j in 0..3 {
        let mut unit = [0.0; 3];
        unit[j] = 1.0;
        let own = crate::matrix::times(q, &strain_to_layer(unit, angle));
        for (row, v) in out.iter_mut().zip(stress_to_laminate(own, angle)) {
            row[j] = v;
        }
    }
    out
}
