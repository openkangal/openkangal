// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nearest point of an element face, flat or curved.

use glam::DVec3;

use crate::element::{face_natural, is_square, sub_triangles};
use crate::model::Model;
use crate::sheet::node_corner;

/// Natural coordinates and place of the point of face `face` of `element`
/// nearest to `p`.
pub(crate) fn nearest_on_face(
    model: &Model,
    element: u32,
    face: usize,
    p: DVec3,
) -> (DVec3, DVec3) {
    let nodes = model.element(element);
    let mut best = (f64::INFINITY, DVec3::ZERO, DVec3::ZERO);
    let offer = |best: &mut (f64, DVec3, DVec3), natural: DVec3| {
        let point = model.position(element, natural);
        let distance = point.distance(p);
        let better = distance < best.0;
        if better {
            *best = (distance, natural, point);
        }
        better
    };
    for triangle in sub_triangles(nodes.len(), face) {
        let corners = triangle.map(|i| node_corner(model, element, i));
        let w = nearest_weights(p, corners.map(|c| c.point));
        let [a, b, c] = corners.map(|c| c.natural);
        offer(&mut best, a * w[0] + b * w[1] + c * w[2]);
    }
    if nodes.len() == 4 {
        return (best.1, best.2);
    }
    let count = nodes.len();
    // Curved: walk along the face from the best flat guess.
    let [origin, along_u, along_v] = [
        face_natural(count, face, 0.0, 0.0),
        face_natural(count, face, 1.0, 0.0),
        face_natural(count, face, 0.0, 1.0),
    ];
    let (eu, ev) = (along_u - origin, along_v - origin);
    let mut natural = best.1;
    for _ in 0..12 {
        let jacobian = model.jacobian(element, natural);
        let (xu, xv) = (jacobian * eu, jacobian * ev);
        let gap = p - model.position(element, natural);
        let (uu, uv, vv) = (xu.dot(xu), xu.dot(xv), xv.dot(xv));
        let det = uu * vv - uv * uv;
        if det <= 0.0 {
            break;
        }
        let (gu, gv) = (xu.dot(gap), xv.dot(gap));
        let moved = natural + eu * ((vv * gu - uv * gv) / det) + ev * ((uu * gv - uv * gu) / det);
        let clamped = clamp_to_face(count, face, moved);
        if clamped.distance(natural) < 1e-14 || !offer(&mut best, clamped) {
            break;
        }
        natural = clamped;
    }
    (best.1, best.2)
}

/// The point of the natural face nearest to `p`, itself on the face's plane.
fn clamp_to_face(count: usize, face: usize, p: DVec3) -> DVec3 {
    let corners = [
        face_natural(count, face, 0.0, 0.0),
        face_natural(count, face, 1.0, 0.0),
        face_natural(count, face, 0.0, 1.0),
    ];
    if is_square(count, face) {
        // The two ways along it are square to each other.
        let part = |to: DVec3| {
            let way = to - corners[0];
            ((p - corners[0]).dot(way) / way.length_squared()).clamp(0.0, 1.0)
        };
        return face_natural(count, face, part(corners[1]), part(corners[2]));
    }
    let w = nearest_weights(p, corners);
    corners[0] * w[0] + corners[1] * w[1] + corners[2] * w[2]
}

/// Weights of the corners at the point of a flat triangle nearest to `p`.
pub(crate) fn nearest_weights(p: DVec3, [a, b, c]: [DVec3; 3]) -> [f64; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (aa, bb, cc) = (ab.dot(ab), ab.dot(ac), ac.dot(ac));
    let det = aa * cc - bb * bb;
    if det > 0.0 {
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        let v = (cc * d1 - bb * d2) / det;
        let w = (aa * d2 - bb * d1) / det;
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
            return [1.0 - v - w, v, w];
        }
    }
    // Outside: the nearest point is on one of the sides.
    let corners = [a, b, c];
    let mut best = (f64::INFINITY, [1.0, 0.0, 0.0]);
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        let side = corners[j] - corners[i];
        let length = side.length_squared();
        let t = if length > 0.0 {
            ((p - corners[i]).dot(side) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let distance = p.distance(corners[i] + t * side);
        if distance < best.0 {
            let mut w = [0.0; 3];
            w[i] = 1.0 - t;
            w[j] = t;
            best = (distance, w);
        }
    }
    best.1
}
