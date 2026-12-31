// SPDX-License-Identifier: AGPL-3.0-or-later
//! The frames the views look along: an origin plane, a picked plane, a view
//! turned on the paper.

use crate::drawing_view as dv;
use glam::DVec3;
use kangal_kernel::geom::Plane;
use kangal_kernel::hlr::ViewFrame;

/// The frame of origin plane `i` of `PLANES` through `origin`: XY seen
/// from +Z (X right), YZ from +X (Y right, Z up), ZX from -Y (X right, Z
/// up, the model's front).
pub(super) fn plane_frame(i: usize, origin: DVec3) -> ViewFrame {
    let (x, y) = match i {
        0 => (DVec3::X, DVec3::Y),
        1 => (DVec3::Y, DVec3::Z),
        _ => (DVec3::X, DVec3::Z),
    };
    ViewFrame { origin, x, y }
}

/// `frame` with what it shows turned by `turn` on the paper, counter-
/// clockwise.
pub(super) fn turned(frame: &ViewFrame, turn: f64) -> ViewFrame {
    if turn == 0.0 {
        return *frame;
    }
    let (s, c) = turn.sin_cos();
    ViewFrame {
        origin: frame.origin,
        x: (frame.x * c - frame.y * s).normalize(),
        y: (frame.x * s + frame.y * c).normalize(),
    }
}

/// The frame of a Front View on a picked plane, through `origin` projected
/// onto it; a face plane's x axis is turned to lie level when it can.
pub(super) fn front_on(plane: &Plane, origin: DVec3) -> Option<ViewFrame> {
    let n = plane.x.cross(plane.y).try_normalize()?;
    // Level: x horizontal (square to Z) when the plane is not horizontal.
    let level = DVec3::Z.cross(n);
    let plane = if level.length() > 1e-6 && n.z.abs() < 1.0 - 1e-9 {
        let x = -level.normalize();
        Plane {
            origin: plane.origin,
            x,
            y: n.cross(x),
        }
    } else {
        plane.clone()
    };
    let o = origin - n * (origin - plane.origin).dot(n);
    dv::front_frame(&plane, o)
}
