// SPDX-License-Identifier: AGPL-3.0-or-later
//! Planes from other geometry: between two planes, tangent to a face, with the
//! axes of a face, normal to a direction.

use super::EPS;
use crate::body::Body;
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use glam::DVec3;
use kangal_kernel::brep::{Face, Surface};
use kangal_kernel::curve::Circle;
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;
use std::sync::Arc;

/// The plane at `ratio` of the way from plane `a` to plane `b` (the
/// Plane Between): for parallel planes the plane parallel to `a` at that
/// share of the distance (its axes are `a`'s); for planes at an angle the
/// plane through their common line turned from `a` by that share of the
/// angle between them, the normals of the two turned to agree first, so
/// the result lies in the sector of the smaller angle. The origin is the
/// point of the result nearest `a`'s origin.
pub fn plane_between(a: &Plane, b: &Plane, ratio: f64) -> Plane {
    let n1 = a.normal();
    let n2 = if b.normal().dot(n1) < 0.0 {
        -b.normal()
    } else {
        b.normal()
    };
    let d = n1.cross(n2);
    if d.length() <= 1e-9 {
        // Parallel: along the common normal.
        let gap = n1.dot(b.origin - a.origin);
        return Plane {
            origin: a.origin + n1 * (gap * ratio),
            ..*a
        };
    }
    // The common line: its point nearest a's origin.
    let (h1, h2) = (n1.dot(a.origin), n2.dot(b.origin));
    let on_line = (n2 * h1 - n1 * h2).cross(d) / d.length_squared();
    let axis = d.normalize();
    let q = on_line + axis * axis.dot(a.origin - on_line);
    let angle = n1.angle_between(n2) * ratio;
    let n = (n1 * angle.cos() + axis.cross(n1) * angle.sin()).normalize();
    // The first axis along the common line keeps the frame upright.
    let origin = a.origin - n * n.dot(a.origin - q);
    Plane {
        origin,
        x: axis,
        y: n.cross(axis),
    }
}

/// Do the axes of plane feature `id` come from a planar face (the kernel's
/// frame of that face, which says nothing about the plane's definition)?
/// True for an offset or parallel copy of a face, through any chain of such
/// copies; false for an origin plane, an axis system plane and a plane
/// whose definition builds its own axes (docs/design/sketch-frame.md).
pub fn plane_axes_from_face(doc: &Document, id: FeatureId) -> bool {
    let mut id = id;
    // A chain of copies is short; the bound only guards a malformed file.
    for _ in 0..64 {
        let Some(FeatureKind::RefPlane(def)) = doc.feature(id).map(|f| &f.kind) else {
            return false;
        };
        match def.axes_from() {
            Some(Reference::Plane(next)) => id = *next,
            Some(Reference::Sub(_)) => return true,
            _ => return false,
        }
    }
    false
}

/// The resolver of the model as the last update left it (dialogs, previews,
/// picking): faces are looked up in their body's final solid.
pub fn final_body(built: &Build) -> impl Fn(FeatureId) -> Option<Arc<Body>> + '_ {
    move |f| built.body(built.home(f))
}

/// The plane tangent to the curved `face` at the projection of `q` onto its
/// surface: the normal points out of the material, `x` follows the
/// surface's axis where the plane is not normal to it (cylinder, cone,
/// torus) and otherwise the world z, y or x axis, the first not normal to
/// the plane. Refused when the projection is not unique (`q` on the axis,
/// at the centre, or on a torus's centre circle) or falls on a cone's apex.
/// See docs/design/up-to-surface.md.
pub(super) fn tangent_plane(face: &Face, q: DVec3) -> Result<Plane, &'static str> {
    // The distance from `q` to the line through `o` along the unit `d`.
    let off_axis = |o: DVec3, d: DVec3| (q - o).reject_from_normalized(d).length();
    let (ambiguous, axis) = match &face.surface {
        Surface::Cylinder(c) => (off_axis(c.frame.origin, c.frame.z) <= EPS, Some(c.frame.z)),
        Surface::Cone(c) => {
            let at_apex = face.surface.closest(q).1.distance(c.apex()) <= EPS;
            (
                at_apex || off_axis(c.frame.origin, c.frame.z) <= EPS,
                Some(c.frame.z),
            )
        }
        Surface::Sphere(s) => (q.distance(s.frame.origin) <= EPS, None),
        Surface::Torus(t) => {
            let radial = (q - t.frame.origin).reject_from_normalized(t.frame.z);
            let centre = t.frame.origin + radial.normalize_or_zero() * t.major;
            (
                radial.length() <= EPS || q.distance(centre) <= EPS,
                Some(t.frame.z),
            )
        }
        // A free-form face: the nearest point found counts.
        _ => (false, None),
    };
    if ambiguous {
        return Err("err_plane_tangent_point");
    }
    let (uv, origin) = face.surface.closest(q);
    let n = face.normal(uv);
    // Where a free-form face comes to a point it has no normal.
    if !n.is_normalized() {
        return Err("err_plane_tangent_point");
    }
    let x = axis
        .into_iter()
        .chain([DVec3::Z, DVec3::Y, DVec3::X])
        .map(|d| d.reject_from_normalized(n))
        .find(|d| d.length() > 1e-6)
        .ok_or("err_bad_value")?
        .normalize();
    Ok(Plane {
        origin,
        x,
        y: n.cross(x),
    })
}

/// The angle of `p` about `circle`'s centre, in its frame.
pub(super) fn angle_on(circle: &Circle, p: DVec3) -> f64 {
    let d = p - circle.center;
    d.dot(circle.y).atan2(d.dot(circle.x))
}

/// The unit tangent of `circle` at angle `t` (in the direction of rising
/// `t`).
pub(super) fn circle_tangent(circle: &Circle, t: f64) -> DVec3 {
    (circle.y * t.cos() - circle.x * t.sin()).normalize()
}

/// `t` moved by whole turns into `[t0, t0 + 2 pi)`.
pub(super) fn turn_into(t: f64, t0: f64) -> f64 {
    t0 + (t - t0).rem_euclid(TAU)
}

/// The x axis of a plane by Equation with the unit normal `n`. A plane parallel
/// to a standard plane takes that plane's H axis, as usual: x for a normal
/// along z (xy plane), y along x (yz plane), z along y (zx plane), so a sketch
/// on `0x + 0y + 1z = 28` has H along the model's X. Any other normal:
/// [`axis_normal_to`]. (A plane normal to a curve keeps [`axis_normal_to`]
/// throughout: its frame follows the curve.)
pub(super) fn equation_axis(n: DVec3) -> DVec3 {
    for (normal, h) in [
        (DVec3::Z, DVec3::X),
        (DVec3::X, DVec3::Y),
        (DVec3::Y, DVec3::Z),
    ] {
        if n.cross(normal).length() <= 1e-9 {
            return h;
        }
    }
    axis_normal_to(n)
}

/// A unit vector normal to the unit `n`: the first of the world z, y and x
/// axes (in that order) not along `n`, made normal to it. The x axis of a
/// plane whose definition gives only its normal.
pub(super) fn axis_normal_to(n: DVec3) -> DVec3 {
    [DVec3::Z, DVec3::Y, DVec3::X]
        .into_iter()
        .map(|d| d.reject_from_normalized(n))
        .find(|d| d.length() > 1e-6)
        .unwrap_or(DVec3::X)
        .normalize()
}

/// The eigenvalues of the symmetric 3 x 3 matrix `m` (rows), smallest
/// first, with their unit eigenvectors (cyclic Jacobi rotations).
pub(crate) fn symmetric_eigen(m: [[f64; 3]; 3]) -> [(f64, DVec3); 3] {
    let mut a = m;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..64 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-300) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() <= 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A <- J^T A J with the rotation J in the (p, q) plane.
            for row in a.iter_mut() {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut out = [0, 1, 2].map(|i| (a[i][i], DVec3::new(v[0][i], v[1][i], v[2][i]).normalize()));
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}
