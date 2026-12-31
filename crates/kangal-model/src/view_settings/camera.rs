// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the view looks from, as front ends tell it and views are stored
//! with it.

use glam::{DQuat, DVec3};
use kangal_kernel::geom::Plane;

/// A view of the model, whatever the size of the window that shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraState {
    /// The point in the middle of the view.
    pub target: DVec3,
    /// From the model's axes to the view's: x right, y up, z towards the
    /// viewer.
    pub rot: DQuat,
    /// How much of the model the view takes in from top to bottom at the
    /// target, mm.
    pub height: f64,
    pub perspective: bool,
}

impl CameraState {
    /// The direction of the view's `v` in the model.
    pub fn in_model(&self, v: DVec3) -> DVec3 {
        self.rot.inverse() * v
    }

    /// Does the view look straight at `plane`, its x axis to the right?
    pub fn faces(&self, plane: &Plane) -> bool {
        let same = |a: DVec3, b: DVec3| a.normalize_or_zero().dot(b) > 1.0 - 1e-6;
        same(plane.x, self.in_model(DVec3::X)) && same(plane.y, self.in_model(DVec3::Y))
    }
}
