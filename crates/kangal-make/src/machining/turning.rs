// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a part is turned: the faces round about its main axis that a
//! turning tool gets to from outside, or along the axis.

use crate::part::Part;
use glam::DVec3;
use kangal_kernel::geom::Frame;
use kangal_kernel::surface::Surface;

/// Axes that agree so well are one (mm, and 1).
const SAME: f64 = 1e-5;

/// A turned face is met in at least so many of the sectors round the axis;
/// a keyway or a flat may take the others.
const SECTORS: usize = 24;
const ROUND: usize = 16;

/// The axis a part is turned about, and what is turned.
#[derive(Clone, Debug)]
pub struct Turned {
    pub origin: DVec3,
    pub axis: DVec3,
    /// Round about the axis, by face.
    pub faces: Vec<bool>,
    /// Reached by a turning tool, by spot.
    pub reached: Vec<bool>,
    /// The largest diameter and the length.
    pub diameter: f64,
    pub length: f64,
}

fn frame(surface: &Surface) -> Option<&Frame> {
    match surface {
        Surface::Cylinder(c) => Some(&c.frame),
        Surface::Cone(c) => Some(&c.frame),
        Surface::Torus(t) => Some(&t.frame),
        _ => None,
    }
}

fn about(surface: &Surface, origin: DVec3, axis: DVec3) -> bool {
    let on = |p: DVec3| (p - origin).cross(axis).length() < SAME;
    match surface {
        Surface::Plane(p) => p.normal().cross(axis).length() < SAME,
        Surface::Sphere(s) => on(s.frame.origin),
        other => frame(other).is_some_and(|f| f.z.cross(axis).length() < SAME && on(f.origin)),
    }
}

/// The faces that go round the axis, alone or with others of the same
/// outline: the floor of a pocket beside the axis is square to it, too, but
/// lies on one side.
fn whole_rounds(
    part: &Part,
    axis: DVec3,
    radial: &impl Fn(DVec3) -> DVec3,
    about: impl Fn(usize) -> bool,
) -> Vec<bool> {
    let (x, y) = axis.any_orthonormal_pair();
    let near = 1e-3 * part.size();
    // The outline: along the axis and away from it; the sectors met.
    let mut outlines: Vec<([f64; 4], [bool; SECTORS], Vec<usize>)> = Vec::new();
    for face in (0..part.solid.faces.len()).filter(|f| about(*f)) {
        let [lo, hi] = part.reach(face, axis);
        let mut far = [f64::INFINITY, f64::NEG_INFINITY];
        let mut met = [false; SECTORS];
        for s in part.on(face) {
            let r = radial(s.p);
            far = [far[0].min(r.length()), far[1].max(r.length())];
            let turn = r.dot(y).atan2(r.dot(x)) / std::f64::consts::TAU + 0.5;
            met[((turn * SECTORS as f64) as usize).min(SECTORS - 1)] = true;
        }
        let own = [lo, hi, far[0], far[1]];
        let like = |o: &[f64; 4]| o.iter().zip(own).all(|(a, b)| (a - b).abs() < near);
        match outlines.iter_mut().find(|o| like(&o.0)) {
            Some(o) => {
                o.1.iter_mut().zip(met).for_each(|(a, b)| *a |= b);
                o.2.push(face);
            }
            None => outlines.push((own, met, vec![face])),
        }
    }
    let mut on = vec![false; part.solid.faces.len()];
    for (_, met, faces) in outlines {
        let round = met.iter().filter(|m| **m).count() >= ROUND;
        faces.into_iter().for_each(|f| on[f] = round);
    }
    on
}

/// How far the part reaches from the axis. The farthest corner of its
/// triangles says about which way; there it is looked for on the faces, whose
/// rounds stand beyond the triangles where they are not about this axis.
fn farthest(part: &Part, origin: DVec3, axis: DVec3, radial: &impl Fn(DVec3) -> DVec3) -> f64 {
    let corners = part.mesh.tris.iter().flat_map(|t| t.p).map(radial);
    let first = corners.fold(DVec3::ZERO, |a, b| {
        match b.length_squared() > a.length_squared() {
            true => b,
            false => a,
        }
    });
    let Some(mut way) = first.try_normalize() else {
        return 0.0;
    };
    let mut most = first.length();
    // A corner of a triangle is at most a segment, a tenth of the angle one,
    // from the farthest place.
    for step in [1.25e-2, 1.6e-3, 2e-4] {
        let side = axis.cross(way);
        let turned = |k: i32| {
            let (s, c) = (step * f64::from(k)).sin_cos();
            way * c + side * s
        };
        let ways: Vec<DVec3> = (-8..=8).map(turned).collect();
        for (d, [_, end]) in ways.iter().zip(part.spans(&ways)) {
            let reach = end - origin.dot(*d);
            if reach > most {
                (most, way) = (reach, *d);
            }
        }
    }
    most
}

/// `None` for a part with no round face.
pub fn turned(part: &Part) -> Option<Turned> {
    let faces = &part.solid.faces;
    let round = |f: &Frame| -> f64 {
        let same = faces
            .iter()
            .enumerate()
            .filter(|(_, g)| frame(&g.surface).is_some() && about(&g.surface, f.origin, f.z));
        same.map(|(i, _)| part.area(i)).sum()
    };
    let axes = faces.iter().filter_map(|f| frame(&f.surface));
    let best = axes
        .map(|f| (round(f), f))
        .fold(None, |a: Option<(f64, &Frame)>, b| match a {
            Some(a) if a.0 >= b.0 * (1.0 - 1e-9) => Some(a),
            _ => Some(b),
        })?;
    let (origin, axis) = (best.1.origin, best.1.z);
    let radial = |p: DVec3| {
        let r = p - origin;
        r - axis * r.dot(axis)
    };
    let on = whole_rounds(part, axis, &radial, |i| {
        about(&faces[i].surface, origin, axis)
    });
    let reached = part.spots.iter().map(|s| {
        let from = s.p + s.n * part.off();
        let out = radial(s.p).normalize_or(axis);
        // From outside for what looks outwards, along the axis for a bore.
        on[s.face]
            && ([out, axis, -axis].into_iter()).any(|d| s.n.dot(d) > -SAME && part.open(from, d))
    });
    let reached: Vec<bool> = reached.collect();
    let ends = part.spans(&[axis])[0];
    Some(Turned {
        origin,
        axis,
        faces: on,
        reached,
        diameter: 2.0 * farthest(part, origin, axis, &radial),
        length: ends[1] - ends[0],
    })
}
