// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes, pockets, bosses and letters (docs/design/small-detail.md,
//! "Islands"): the faces reached from an inner loop of a face without passing
//! another inner loop. A blind hole hangs on one loop, a through hole on two,
//! a branched channel on more.

use super::look::{Look, Use};
use super::{measure, Detail, Kind};
use crate::brep::FaceId;
use crate::surface::Surface;
use glam::DVec3;

/// An island of more faces is no small detail.
const MOST: usize = 600;

/// Axes this near to each other are one (mm, and the sine of an angle).
const SAME: f64 = 1e-5;

/// The faces of a thread stay within this many times the radius of the hole
/// they are cut in.
const THREAD: f64 = 1.5;

struct Island {
    faces: Vec<FaceId>,
    /// The loops it stands in.
    rims: Vec<Use>,
}

pub(super) fn find(look: &Look, below: f64) -> Vec<Detail> {
    find_but(look, below, &[])
}

/// Those but the ones of `not`, whose faces are free for others.
pub(super) fn find_but(look: &Look, below: f64, not: &[Vec<FaceId>]) -> Vec<Detail> {
    let mut all: Vec<Detail> = Vec::new();
    for (face, f) in look.solid.faces.iter().enumerate() {
        for ring in 1..f.loops.len() {
            let rim = Use { face, ring };
            if all.iter().any(|d| is_beyond(look, rim, d)) {
                // Seen from its other end.
                continue;
            }
            let found = island(look, rim, below).and_then(|i| told(look, &i, below));
            all.extend(found);
        }
    }
    all.retain(|d| !not.contains(&d.faces));
    // A hole in a small boss goes with it.
    all.sort_by_key(|d| std::cmp::Reverse(d.faces.len()));
    let mut out: Vec<Detail> = Vec::new();
    for d in all {
        let is_new = |d: &Detail| {
            let with = |o: &Detail| d.faces.iter().any(|f| o.faces.binary_search(f).is_ok());
            !out.iter().any(with)
        };
        if is_new(&d) {
            out.push(d);
        }
    }
    out
}

/// Do the faces behind `rim` belong to `d`?
fn is_beyond(look: &Look, rim: Use, d: &Detail) -> bool {
    let first = look.solid.faces[rim.face].loops[rim.ring].first();
    let next = first.and_then(|c| look.across(rim.face, c.edge));
    next.is_some_and(|u| d.faces.binary_search(&u.face).is_ok())
        && d.faces.binary_search(&rim.face).is_err()
}

fn island(look: &Look, rim: Use, below: f64) -> Option<Island> {
    let solid = look.solid;
    let mut rims = vec![rim];
    let mut faces: Vec<FaceId> = Vec::new();
    let mut is_in = vec![false; solid.faces.len()];
    for c in &solid.faces[rim.face].loops[rim.ring] {
        let next = look.across(rim.face, c.edge)?;
        if next.ring > 0 {
            // Two faces with a common inner loop: nothing between them.
            return None;
        }
        if !std::mem::replace(&mut is_in[next.face], true) {
            faces.push(next.face);
        }
    }
    let mut k = 0;
    while k < faces.len() {
        let f = faces[k];
        k += 1;
        if f == rim.face || faces.len() > MOST || !look.may_be_small(f, below) {
            return None;
        }
        for c in solid.faces[f].loops.iter().flatten() {
            let Some(next) = look.across(f, c.edge) else {
                continue;
            };
            if is_in[next.face] {
                continue;
            }
            if next.ring > 0 {
                if !rims.contains(&next) {
                    rims.push(next);
                }
                continue;
            }
            is_in[next.face] = true;
            faces.push(next.face);
        }
    }
    // Every loop it stands in borders on it all along.
    let borders = |u: &Use| {
        let ring = &solid.faces[u.face].loops[u.ring];
        let on = |c: &crate::brep::CoEdge| look.across(u.face, c.edge).map(|n| is_in[n.face]);
        !is_in[u.face] && ring.iter().all(|c| on(c) == Some(true))
    };
    if !rims.iter().all(borders) {
        return None;
    }
    faces.sort_unstable();
    Some(Island { faces, rims })
}

/// What the island is and how large; `None` when it is larger than `below`.
fn told(look: &Look, island: &Island, below: f64) -> Option<Detail> {
    let cloud = look.cloud(&island.faces);
    let hole = hole(look, &island.faces);
    let (kind, size) = match hole {
        Some(diameter) => (Kind::Hole, diameter),
        None => {
            let host = island.rims[0].face;
            let middle = cloud.iter().sum::<DVec3>() / cloud.len().max(1) as f64;
            let out = look.outward(host, middle);
            let face = &look.solid.faces[host].surface;
            let above = |p: &DVec3| (*p - face.closest(*p).1).dot(look.outward(host, *p));
            let some = cloud.iter().step_by((cloud.len() / 64).max(1));
            let height: f64 = some.map(above).sum();
            let kind = match height > 0.0 {
                true => Kind::Raised,
                false => Kind::Sunk,
            };
            (
                kind,
                measure::sides(&cloud, out, &|d| look.farthest(&island.faces, d))[1],
            )
        }
    };
    (size <= below * (1.0 + 1e-9)).then(|| Detail {
        kind,
        faces: island.faces.clone(),
        size,
    })
}

/// The largest diameter of a round hole of these faces; `None` when they are
/// none: all are round about one axis or square to it, and one at least is a
/// cylinder the material lies outside of. Other faces may be there when they
/// stay about the axis (a thread that was modelled). A boss with a hole in it
/// is none: its widest wall has the material inside.
fn hole(look: &Look, faces: &[FaceId]) -> Option<f64> {
    let hollow = |f: &FaceId| {
        let face = &look.solid.faces[*f];
        match &face.surface {
            // The normal of a cylinder leads away from its axis.
            Surface::Cylinder(c) if face.reversed => Some((c.frame.origin, c.frame.z, c.radius)),
            _ => None,
        }
    };
    let widest = faces.iter().filter_map(hollow);
    let (origin, axis, radius) = widest.max_by(|a, b| a.2.total_cmp(&b.2))?;
    let beside = |p: DVec3| (p - origin).reject_from_normalized(axis).length();
    let on_axis =
        |p: DVec3, d: DVec3| beside(p) < SAME && d.cross(axis).length() < SAME * d.length();
    let fits = |f: &FaceId| match &look.solid.faces[*f].surface {
        Surface::Plane(p) => p.normal().cross(axis).length() < SAME,
        Surface::Cylinder(c) => on_axis(c.frame.origin, c.frame.z),
        Surface::Cone(c) => on_axis(c.frame.origin, c.frame.z),
        Surface::Torus(t) => on_axis(t.frame.origin, t.frame.z),
        Surface::Sphere(s) => beside(s.frame.origin) < SAME,
        _ => (look.points[*f].iter()).all(|p| beside(*p) <= THREAD * radius),
    };
    if !faces.iter().all(fits) {
        return None;
    }
    let far = |f: &FaceId| look.points[*f].iter().map(|p| beside(*p));
    let stands = |f: &FaceId| {
        let face = &look.solid.faces[*f];
        !face.reversed
            && matches!(face.surface, Surface::Cylinder(_) | Surface::Cone(_))
            && far(f).any(|r| r > radius + SAME)
    };
    if faces.iter().any(stands) {
        return None;
    }
    Some(2.0 * faces.iter().flat_map(far).fold(radius, f64::max))
}
