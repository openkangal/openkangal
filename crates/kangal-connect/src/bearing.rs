// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far from its axis a bolt presses (docs/design/connections.md,
//! "Bolts"): the faces under heads are often whole flanges, of which a bolt
//! only loads the ring under its own head.

use crate::body::Body;
use crate::bolt::Bearing;
use crate::round::off_axis;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_geom::surface::Surface;
use std::f64::consts::PI;

/// The nearest and the farthest point of these faces from the axis.
fn extent(body: &Body, faces: &[FaceId], origin: DVec3, axis: DVec3) -> [f64; 2] {
    let corners = faces.iter().flat_map(|f| body.tris[*f].iter().flatten());
    corners
        .map(|p| off_axis(*p, origin, axis))
        .fold([f64::INFINITY, 0.0], |[near, far], r| {
            [near.min(r), far.max(r)]
        })
}

/// The outer radius of the ring on which these bearings press, mm: for a
/// round head its rim, for flats around it the circle of the same area. The
/// common area counts, so a part that ends under the head makes it smaller.
/// For a thread it is the radius of the hole.
pub(crate) fn outer_radius(
    bodies: &[Body],
    bearings: &[Bearing],
    origin: DVec3,
    axis: DVec3,
) -> f64 {
    let area: f64 = bearings.iter().map(|b| b.area).sum();
    let mut ring = [f64::INFINITY, 0.0_f64];
    let mut flat = true;
    for b in bearings {
        let part = extent(&bodies[b.part], &b.part_faces, origin, axis);
        if area <= 0.0 {
            ring[1] = ring[1].max(part[1]);
            continue;
        }
        let fastener = &bodies[b.fastener];
        let own = extent(fastener, &b.fastener_faces, origin, axis);
        ring[0] = ring[0].min(own[0].max(part[0]));
        ring[1] = ring[1].max(own[1].min(part[1]));
        let is_flat = |f: &FaceId| matches!(fastener.solid.faces[*f].surface, Surface::Plane(_));
        flat &= b.fastener_faces.iter().all(is_flat);
    }
    match flat && area > 0.0 {
        true => (area / PI + ring[0] * ring[0]).sqrt().min(ring[1]),
        false => ring[1],
    }
}
