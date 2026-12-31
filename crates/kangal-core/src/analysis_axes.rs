// SPDX-License-Identifier: AGPL-3.0-or-later
//! The directions of what acts at a point, as vectors of the part
//! (docs/design/analysis-options.md, "From a point").

use crate::analysis::{PointAxes, Support};
use crate::analysis_state::face_of;
use crate::build::Shape;
use glam::DVec3;
use kangal_kernel::surface::Surface;

/// Three directions square to each other; `None`: they are those of a face,
/// and there is none or it is neither flat nor round. `first`: that face.
pub fn directions(solid: &Shape, axes: PointAxes, first: Option<usize>) -> Option<[DVec3; 3]> {
    if let Some(own) = axes.directions() {
        return Some(own.map(DVec3::from));
    }
    let (x, y) = match &solid.solid.faces.get(first?)?.surface {
        Surface::Plane(p) => (p.x, p.y),
        Surface::Cylinder(c) => (c.frame.x, c.frame.y),
        Surface::Cone(c) => (c.frame.x, c.frame.y),
        _ => return None,
    };
    // Of a frame that is a mirror image the third one is turned round.
    Some([x, y, x.cross(y)])
}

/// The same with the first face among `supports`.
pub fn directions_on(solid: &Shape, axes: PointAxes, supports: &[Support]) -> Option<[DVec3; 3]> {
    directions(solid, axes, supports.iter().find_map(|s| face_of(solid, s)))
}

/// `along` the directions as a vector of the part.
pub fn in_part(directions: [DVec3; 3], along: [f64; 3]) -> DVec3 {
    (0..3).map(|k| directions[k] * along[k]).sum()
}
