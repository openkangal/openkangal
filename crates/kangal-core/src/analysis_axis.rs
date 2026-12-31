// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line round and flat faces of a turned part lie about
//! (docs/design/heat.md, "Turning surfaces").

use crate::analysis_symbols::axis_of;
use crate::build::Shape;
use glam::DVec3;
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;

/// The axis of the first of `faces` that is round; with flat ones alone that of
/// the largest circle around them.
pub fn axis_of_faces(solid: &Shape, faces: &[usize]) -> Option<(DVec3, DVec3)> {
    let round = |f: &usize| {
        axis_of(solid, *f).or_else(|| match &solid.solid.faces.get(*f)?.surface {
            Surface::Torus(t) => Some((t.frame.origin, t.frame.z)),
            _ => None,
        })
    };
    if let Some(found) = faces.iter().find_map(round) {
        return Some(found);
    }
    let flat = faces.iter().filter_map(|f| solid.solid.faces.get(*f));
    let flat = flat.filter(|f| matches!(f.surface, Surface::Plane(_)));
    let edges = flat.flat_map(|f| f.loops.iter().flatten().map(|c| c.edge));
    let circles = edges.filter_map(|e| match &solid.solid.edges.get(e)?.curve {
        Curve::Circle(c) => Some(c),
        _ => None,
    });
    let largest = circles.max_by(|a, b| a.radius.total_cmp(&b.radius))?;
    Some((largest.center, largest.normal().try_normalize()?))
}
