// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plane chart a curved face is triangulated in.

use super::*;

/// The scale of the parameter plane used for Delaunay decisions at `uv`: the
/// lengths of the parameter derivatives (the surface metric; the
/// parametrisations are orthogonal), with the straight direction of
/// cylinders and cones compressed. Chord error only limits edges along curved
/// directions, so triangles may be long along rulings, as in the structured
/// grid; without the compression a slanted boundary makes Delaunay triangles
/// span several segments around the axis.
fn metric_at(surface: &Surface, uv: DVec2) -> DVec2 {
    let [su, sv] = surface.d1(uv);
    let s = DVec2::new(su.length(), sv.length());
    match surface {
        Surface::Cylinder(_) | Surface::Cone(_) => DVec2::new(s.x, s.y / RULING_COMPRESSION),
        _ => s,
    }
}

impl Chart<'_> {
    /// The point of the surface at plane position `w`.
    pub(super) fn eval(&self, w: DVec2) -> DVec3 {
        match self {
            Chart::Param(s, _) => s.eval(w),
            Chart::Developed { surface, .. } => surface.eval(self.uv(w)),
            Chart::Stereo {
                centre,
                r,
                d,
                e1,
                e2,
            } => {
                let s = *centre - *d * *r;
                let g = *d * (2.0 * r) + *e1 * w.x + *e2 * w.y;
                s + g * (4.0 * r * r / g.length_squared())
            }
        }
    }

    /// The surface normal (not the face's outward normal) at `w`.
    pub(super) fn normal(&self, w: DVec2) -> DVec3 {
        match self {
            Chart::Param(s, _) => s.normal(w),
            Chart::Developed { surface, .. } => surface.normal(self.uv(w)),
            Chart::Stereo { centre, .. } => (self.eval(w) - *centre).normalize(),
        }
    }

    /// Surface parameters of plane position `w` (developed cone).
    pub(super) fn uv(&self, w: DVec2) -> DVec2 {
        match self {
            Chart::Developed {
                cone, k, phi_mid, ..
            } => {
                let rho = w.length();
                let a = w.y.atan2(w.x) - phi_mid;
                let phi = phi_mid + (a + PI).rem_euclid(TAU) - PI;
                let s = cone.half_angle.sin().abs();
                let v = (rho * s - cone.radius) / cone.half_angle.tan();
                DVec2::new(phi / k, v)
            }
            _ => w,
        }
    }

    /// The plane position of a point with surface parameters `uv`.
    pub(super) fn developed(cone: &Cone, k: f64, uv: DVec2) -> DVec2 {
        let rho = (cone.radius_at(uv.y) / cone.half_angle.sin().abs()).max(0.0);
        let phi = k * uv.x;
        DVec2::new(rho * phi.cos(), rho * phi.sin())
    }

    pub(super) fn project(&self, p: DVec3) -> DVec2 {
        match self {
            Chart::Stereo {
                centre,
                r,
                d,
                e1,
                e2,
            } => {
                let x = p - (*centre - *d * *r);
                let f = 2.0 * r / x.dot(*d);
                DVec2::new(x.dot(*e1), x.dot(*e2)) * f
            }
            _ => unreachable!("only spheres are projected from space"),
        }
    }

    /// Scale of the plane for Delaunay decisions at `w`.
    /// A linear map of the plane near `w` under which Delaunay decisions
    /// are taken (positive determinant).
    pub(super) fn metric(&self, w: DVec2) -> DMat2 {
        match self {
            Chart::Param(s, q) => DMat2::from_diagonal(metric_at(s, w) * *q),
            // Isometric, but the rulings (radial lines) are straight: compress
            // along them as in the parameter plane of a cylinder.
            Chart::Developed { .. } => {
                let r = w.length();
                if r <= 1e-12 {
                    return DMat2::IDENTITY;
                }
                let (er, et) = (w / r, w.perp() / r);
                // Rows: er / RULING_COMPRESSION, et.
                DMat2::from_cols(
                    DVec2::new(er.x / RULING_COMPRESSION, et.x),
                    DVec2::new(er.y / RULING_COMPRESSION, et.y),
                )
            }
            // Conformal: circles on the sphere are circles in the plane.
            Chart::Stereo { .. } => DMat2::IDENTITY,
        }
    }

    /// Length of the mesh edge from `a` to `b` (chart positions; `pa`, `pb`
    /// the points in space) for choosing the edge to split: along the
    /// surface in the parameter plane (a periodic surface can bring the two
    /// ends close in space although the edge wraps around it), the chord in
    /// the other charts (which embed the face in the plane).
    pub(super) fn length(&self, a: DVec2, b: DVec2, pa: DVec3, pb: DVec3) -> f64 {
        match self {
            Chart::Param(s, q) => {
                let [su, sv] = s.d1((a + b) / 2.0);
                let d = b - a;
                (d.x * su.length() * q.x)
                    .hypot(d.y * sv.length() * q.y)
                    .max(pa.distance(pb) * q.min_element())
            }
            _ => pa.distance(pb),
        }
    }

    /// An interior edge between `a` and `b` turns too much around the
    /// surface to be judged by its midpoint alone.
    pub(super) fn turns_too_much(&self, a: DVec2, b: DVec2) -> bool {
        match self {
            Chart::Param(s, _) => {
                let (ang_u, ang_v) = angular(s);
                let d = b - a;
                (ang_u && d.x.abs() > FRAC_PI_4) || (ang_v && d.y.abs() > FRAC_PI_4)
            }
            Chart::Developed { k, .. } => {
                // At the apex the turn is not defined (and the edge is a ruling).
                let tiny = 1e-12 * (1.0 + a.length().max(b.length()));
                if a.length() <= tiny || b.length() <= tiny {
                    return false;
                }
                let turn = a.perp_dot(b).atan2(a.dot(b)).abs() / k.abs();
                turn > FRAC_PI_4
            }
            Chart::Stereo { .. } => self.normal(a).dot(self.normal(b)) < FRAC_PI_4.cos(),
        }
    }
}

/// Which parameters of the surface are angles.
fn angular(surface: &Surface) -> (bool, bool) {
    match surface {
        Surface::Plane(_) => (false, false),
        Surface::Cylinder(_) | Surface::Cone(_) => (true, false),
        Surface::Sphere(_) | Surface::Torus(_) => (true, true),
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => (false, false),
    }
}

/// Chord tolerance of a curved face (distance along the normal): twice the
/// sagitta of one segment on the surface's (smallest) radius of curvature,
/// so a triangle spanning one segment passes and one spanning two does not.
///
/// A general B-spline surface follows its display radius (the sampled
/// curvature without the samples next to poles, where a rational patch's
/// spikes), taken as at least [`SIZE_FLOOR`] of the face's size across (the
/// second largest extent of the box of its boundary `pts`), so one bad
/// sample cannot make a face of a few hundred thousand triangles. The floor
/// bounds the radius, not the tolerance: a floor on the tolerance itself
/// grows with the face while the sagitta does not, and coarsened a long
/// thin sweep (a tube of radius 1.8 over 57 across) thirteen times past its
/// own display tolerance.
pub(super) fn chord_tolerance(surface: &Surface, pts: &[DVec3], steps: Steps) -> f64 {
    if let Some(sag) = steps.sag {
        return match surface {
            Surface::Plane(_) => f64::INFINITY,
            // Both directions leave their share.
            Surface::Sphere(_) | Surface::Torus(_) => (2.0 * sag).max(tol::LINEAR),
            _ => (1.25 * sag).max(tol::LINEAR),
        };
    }
    let sagitta = |radius: f64| 2.0 * radius * (1.0 - (PI / steps.v as f64).cos());
    let radius = match surface {
        Surface::Plane(_) => return f64::INFINITY,
        Surface::Cylinder(c) => c.radius,
        Surface::Sphere(s) => s.radius,
        Surface::Torus(t) => t.minor,
        Surface::Extrusion(x) => x.min_radius(),
        Surface::Sweep(x) => x.min_radius(),
        Surface::Bspline(x) => {
            let Some(&first) = pts.first() else {
                return sagitta(x.display_radius()).max(tol::LINEAR);
            };
            let (lo, hi) = pts
                .iter()
                .fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            let mut ext = (hi - lo).to_array();
            ext.sort_by(f64::total_cmp);
            return sagitta(x.display_radius().max(SIZE_FLOOR * ext[1])).max(tol::LINEAR);
        }
        Surface::Cone(c) => pts
            .iter()
            .map(|&p| {
                let l = c.frame.to_local(p);
                l.x.hypot(l.y)
            })
            .fold(0.0, f64::max),
    };
    sagitta(radius).max(tol::LINEAR)
}
