// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plain body in place of a complicated one (docs/design/small-detail.md,
//! "Plain bodies"): the smallest box or round bar around it, among those that
//! lie along one of its own directions (its flat faces, its round axes) or of
//! the axes it is drawn in.

use super::measure::{circle, flat, outline, reach, rectangle};
use crate::brep::Solid;
use crate::geom::{Frame, Mesh};
use crate::primitive::{make_box, make_cylinder};
use crate::surface::Surface;
use glam::DVec3;

/// What stands in place of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StandIn {
    Box,
    Cylinder,
}

impl StandIn {
    pub const ALL: [StandIn; 2] = [StandIn::Box, StandIn::Cylinder];
}

/// So many directions of its own are tried, those of the largest faces.
const TRIED: usize = 16;

/// Directions this near to each other are one (the sine of the angle).
const SAME: f64 = 1e-6;

/// The box or the bar around `solid`; `mesh`: its display mesh. `None` for a
/// body without any size.
pub fn stand_in(solid: &Solid, mesh: &Mesh, kind: StandIn) -> Option<Solid> {
    let mut points: Vec<DVec3> = mesh.tris.iter().flat_map(|t| t.p).collect();
    points.extend(&solid.vertices);
    let mut best: Option<(f64, Solid)> = None;
    for n in directions(solid, mesh) {
        let Some((volume, body)) = around(&points, n, kind) else {
            continue;
        };
        // Of equal ones the first: the same answer every time.
        if best.as_ref().is_none_or(|b| volume < b.0 * (1.0 - 1e-6)) {
            best = Some((volume, body));
        }
    }
    best.map(|b| b.1)
}

/// The directions to try, the first those of the largest faces.
fn directions(solid: &Solid, mesh: &Mesh) -> Vec<DVec3> {
    let mut area = vec![0.0; solid.faces.len()];
    for t in &mesh.tris {
        if let Some(a) = area.get_mut(t.face as usize) {
            *a += (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
        }
    }
    let mut own: Vec<(DVec3, f64)> = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        let along = match &face.surface {
            Surface::Plane(p) => p.normal(),
            Surface::Cylinder(c) => c.frame.z,
            Surface::Cone(c) => c.frame.z,
            Surface::Torus(t) => t.frame.z,
            _ => continue,
        };
        match own.iter_mut().find(|o| o.0.cross(along).length() < SAME) {
            Some(o) => o.1 += area[f],
            None => own.push((along, area[f])),
        }
    }
    own.sort_by(|a, b| b.1.total_cmp(&a.1));
    let own = own.into_iter().take(TRIED).map(|o| o.0);
    own.chain([DVec3::X, DVec3::Y, DVec3::Z]).collect()
}

/// The body around `points` along `n`, with its volume.
fn around(points: &[DVec3], n: DVec3, kind: StandIn) -> Option<(f64, Solid)> {
    let n = n.try_normalize()?;
    let (x, y) = n.any_orthonormal_pair();
    let [lo, hi] = reach(points, n);
    let across = outline(flat(points, x, y));
    let high = hi - lo;
    let at = |p: glam::DVec2| x * p.x + y * p.y + n * lo;
    match kind {
        StandIn::Box => {
            let r = rectangle(&across)?;
            let (along, side) = (r.along, r.along.perp());
            let frame = Frame {
                origin: at(along * r.lo.x + side * r.lo.y),
                x: x * along.x + y * along.y,
                y: x * side.x + y * side.y,
                z: n,
            };
            let size = r.sides();
            let body = make_box(&frame, size.x, size.y, high).ok()?;
            Some((r.area() * high, body))
        }
        StandIn::Cylinder => {
            let (middle, radius) = circle(&across)?;
            let frame = Frame {
                origin: at(middle),
                x,
                y,
                z: n,
            };
            let body = make_cylinder(&frame, radius, high).ok()?;
            Some((std::f64::consts::PI * radius * radius * high, body))
        }
    }
}
