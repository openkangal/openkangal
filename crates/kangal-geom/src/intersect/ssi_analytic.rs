// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface / surface intersections in closed form
//! (docs/design/intersections.md §4).
//!
//! The surfaces arrive ordered by [`rank`] (plane < cylinder < cone <
//! sphere < torus). Each case decides its special positions with the
//! tolerances first (parallel, coaxial, through the apex, tangent) and
//! returns exact lines, circles and ellipses, or `None` when the pair in this
//! position has no closed form (then the general method runs).

use super::{parallel, Coincidence, Contact, IsectCurve, IsectGeom, PointKind};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::Plane;
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

pub(crate) fn rank(s: &Surface) -> u32 {
    match s {
        Surface::Plane(_) => 0,
        Surface::Cylinder(_) => 1,
        Surface::Cone(_) => 2,
        Surface::Sphere(_) => 3,
        Surface::Torus(_) => 4,
        // Never in a closed form here (`ssi_extrusion` answers first).
        Surface::Extrusion(_) => 5,
        Surface::Sweep(_) => 6,
        Surface::Bspline(_) => 7,
    }
}

/// Closed-form result: curves and points (with their kind).
#[derive(Default, Debug)]
pub struct Analytic {
    pub curves: Vec<IsectCurve>,
    pub points: Vec<(DVec3, PointKind)>,
}

impl Analytic {
    fn line(&mut self, origin: DVec3, dir: DVec3, range: [f64; 2], contact: Contact) {
        self.curves.push(IsectCurve {
            geom: IsectGeom::Exact {
                curve: Curve::Line(Line {
                    origin,
                    dir: dir.normalize(),
                }),
                range,
            },
            contact,
        });
    }

    fn circle(&mut self, center: DVec3, axis: DVec3, radius: f64, contact: Contact) {
        let x = any_perp(axis);
        self.curves.push(IsectCurve {
            geom: IsectGeom::Exact {
                curve: Curve::Circle(Circle {
                    center,
                    x,
                    y: axis.cross(x),
                    radius,
                }),
                range: [0.0, TAU],
            },
            contact,
        });
    }

    fn circle_axes(&mut self, center: DVec3, x: DVec3, y: DVec3, radius: f64, contact: Contact) {
        self.curves.push(IsectCurve {
            geom: IsectGeom::Exact {
                curve: Curve::Circle(Circle {
                    center,
                    x,
                    y,
                    radius,
                }),
                range: [0.0, TAU],
            },
            contact,
        });
    }

    fn ellipse(&mut self, e: Ellipse) {
        self.curves.push(IsectCurve {
            geom: IsectGeom::Exact {
                curve: Curve::Ellipse(e),
                range: [0.0, TAU],
            },
            contact: Contact::Transversal,
        });
    }

    fn point(&mut self, p: DVec3, kind: PointKind) {
        if !self
            .points
            .iter()
            .any(|(q, _)| q.distance(p) <= tol::LINEAR)
        {
            self.points.push((p, kind));
        }
    }
}

/// A unit vector perpendicular to the unit vector `z`.
fn any_perp(z: DVec3) -> DVec3 {
    let h = if z.x.abs() < 0.6 { DVec3::X } else { DVec3::Y };
    h.reject_from_normalized(z).normalize()
}

/// Whether `a` and `b` are the same surface.
pub fn coincident(a: &Surface, b: &Surface) -> Option<Coincidence> {
    let close = |x: f64, y: f64| (x - y).abs() <= tol::LINEAR;
    let on_axis =
        |o: DVec3, z: DVec3, p: DVec3| (p - o).reject_from_normalized(z).length() <= tol::LINEAR;
    let same = match (a, b) {
        (Surface::Plane(p), Surface::Plane(q)) => {
            let (n, m) = (p.normal(), q.normal());
            if parallel(n, m) && (q.origin - p.origin).dot(n).abs() <= tol::LINEAR {
                return Some(if n.dot(m) > 0.0 {
                    Coincidence::Same
                } else {
                    Coincidence::Opposite
                });
            }
            false
        }
        (Surface::Cylinder(p), Surface::Cylinder(q)) => {
            parallel(p.frame.z, q.frame.z)
                && on_axis(p.frame.origin, p.frame.z, q.frame.origin)
                && close(p.radius, q.radius)
        }
        (Surface::Cone(p), Surface::Cone(q)) => {
            let (zp, zq) = (opening(p), opening(q));
            p.apex().distance(q.apex()) <= tol::LINEAR
                && zp.dot(zq) > 0.0
                && parallel(zp, zq)
                && (p.half_angle.abs() - q.half_angle.abs()).abs() <= tol::ANGULAR
        }
        (Surface::Sphere(p), Surface::Sphere(q)) => {
            p.frame.origin.distance(q.frame.origin) <= tol::LINEAR && close(p.radius, q.radius)
        }
        (Surface::Torus(p), Surface::Torus(q)) => {
            p.frame.origin.distance(q.frame.origin) <= tol::LINEAR
                && parallel(p.frame.z, q.frame.z)
                && close(p.major, q.major)
                && close(p.minor, q.minor)
        }
        // A B-spline surface is oriented by its parameters: a copy with one
        // direction reversed (or the two swapped) is the opposite surface.
        (Surface::Bspline(p), Surface::Bspline(q)) => {
            if std::sync::Arc::ptr_eq(p, q) || p == q {
                return Some(Coincidence::Same);
            }
            return p.is_turned(q).then_some(Coincidence::Opposite);
        }
        // A swept fillet face: its definition, else its exact NURBS form
        // (the pieces of one split face share the definition).
        (Surface::Sweep(p), Surface::Sweep(q)) => {
            if std::sync::Arc::ptr_eq(p, q) || p == q {
                return Some(Coincidence::Same);
            }
            let (Some(x), Some(y)) = (p.to_bspline(), q.to_bspline()) else {
                return None;
            };
            return coincident(&Surface::Bspline(x), &Surface::Bspline(y));
        }
        // A B-spline surface lying on a plane or a cylinder (a flat or a round
        // side of a loft, a converted face).
        (Surface::Plane(p), Surface::Bspline(q)) => return bspline_on_plane(p, q),
        (Surface::Cylinder(c), Surface::Bspline(q)) => return bspline_on_cylinder(c, q),
        // Extrusions are oriented by their curve, not outward.
        (Surface::Extrusion(p), Surface::Extrusion(q)) => {
            return p.coincident(q).map(|same| {
                if same {
                    Coincidence::Same
                } else {
                    Coincidence::Opposite
                }
            });
        }
        _ => false,
    };
    // Curved surfaces all have outward normals: the same surface is always
    // oriented the same way.
    same.then_some(Coincidence::Same)
}

/// Parameters of a B-spline surface to test a coincidence at: four per
/// knot span in each direction and the span ends.
fn coincidence_grid(q: &crate::bspline::BsplineSurface) -> Vec<DVec2> {
    let axis = |dir: usize| -> Vec<f64> {
        let [lo, hi] = q.domain()[dir];
        let mut k: Vec<f64> = q
            .knots(dir)
            .iter()
            .copied()
            .filter(|t| *t >= lo && *t <= hi)
            .collect();
        k.dedup_by(|a, b| (*a - *b).abs() <= tol::PARAM);
        let mut out = Vec::with_capacity(4 * k.len());
        for w in k.windows(2) {
            for j in 0..4 {
                out.push(w[0] + (w[1] - w[0]) * j as f64 / 4.0);
            }
        }
        out.push(hi);
        out
    };
    let (us, vs) = (axis(0), axis(1));
    us.iter()
        .flat_map(|&u| vs.iter().map(move |&v| DVec2::new(u, v)))
        .collect()
}

/// The B-spline surface lies on the plane: every control point does (the
/// surface lies in their convex hull, weights being positive). Oriented
/// by the normals at the middle of the domain.
fn bspline_on_plane(p: &Plane, q: &crate::bspline::BsplineSurface) -> Option<Coincidence> {
    let n = p.normal();
    if q.points()
        .iter()
        .any(|x| (*x - p.origin).dot(n).abs() > tol::LINEAR)
    {
        return None;
    }
    let [[u0, u1], [v0, v1]] = q.domain();
    let m = q.normal(DVec2::new(0.5 * (u0 + u1), 0.5 * (v0 + v1)));
    Some(if m.dot(n) > 0.0 {
        Coincidence::Same
    } else {
        Coincidence::Opposite
    })
}

/// The B-spline surface lies on the cylinder: points on a grid four per
/// knot span lie within the tolerance of it and their normals are radial
/// (a sampled test: a polynomial surface of the degrees a loft or a
/// conversion makes cannot leave the cylinder between such samples by
/// more than the tolerance and come back). The same orientation when the
/// normals point outward.
fn bspline_on_cylinder(c: &Cylinder, q: &crate::bspline::BsplineSurface) -> Option<Coincidence> {
    let (o, z) = (c.frame.origin, c.frame.z);
    let mut sign = 0.0;
    for uv in coincidence_grid(q) {
        let x = q.eval(uv);
        let radial = (x - o).reject_from_normalized(z);
        if (radial.length() - c.radius).abs() > tol::LINEAR {
            return None;
        }
        let r = radial / c.radius;
        let d = q.normal(uv).dot(r);
        if d.abs() < 1.0 - tol::ANGULAR {
            return None;
        }
        if sign == 0.0 {
            sign = d.signum();
        } else if d.signum() != sign {
            return None;
        }
    }
    Some(if sign > 0.0 {
        Coincidence::Same
    } else {
        Coincidence::Opposite
    })
}

/// Direction in which the cone's nappe opens.
fn opening(c: &Cone) -> DVec3 {
    if c.half_angle > 0.0 {
        c.frame.z
    } else {
        -c.frame.z
    }
}

/// The closed form for `a`, `b` (`rank(a) ≤ rank(b)`), or `None`.
pub fn analytic(a: &Surface, b: &Surface) -> Option<Analytic> {
    if let Some(r) = coaxial(a, b) {
        return Some(r);
    }
    match (a, b) {
        (Surface::Plane(p), Surface::Plane(q)) => Some(plane_plane(p, q)),
        (Surface::Plane(p), Surface::Cylinder(c)) => Some(plane_cylinder(p, c)),
        (Surface::Plane(p), Surface::Cone(c)) => plane_cone(p, c),
        (Surface::Plane(p), Surface::Torus(t)) => plane_torus(p, t),
        (Surface::Cylinder(c), Surface::Cylinder(d)) => cylinder_cylinder(c, d),
        (Surface::Cone(c), Surface::Cone(d)) => cone_cone(c, d),
        (Surface::Sphere(s), Surface::Torus(t)) => sphere_torus(s, t),
        _ => None,
    }
}

// --- Surfaces of revolution about a common axis -----------------------------

/// The axis of a surface of revolution.
enum Axis {
    /// A fixed axis (cylinder, cone, torus).
    Fixed(DVec3, DVec3),
    /// Any line through the point (sphere).
    Through(DVec3),
    /// Any line along the direction (plane).
    Along(DVec3),
}

fn axis_of(s: &Surface) -> Axis {
    match s {
        Surface::Plane(p) => Axis::Along(p.normal()),
        Surface::Cylinder(c) => Axis::Fixed(c.frame.origin, c.frame.z),
        Surface::Cone(c) => Axis::Fixed(c.frame.origin, c.frame.z),
        Surface::Sphere(s) => Axis::Through(s.frame.origin),
        Surface::Torus(t) => Axis::Fixed(t.frame.origin, t.frame.z),
        // Not a surface of revolution; never reaches the coaxial cases.
        Surface::Extrusion(x) => Axis::Along(x.frame.z),
        Surface::Sweep(x) => match x.revolved() {
            Some(r) => Axis::Fixed(r.torus.frame.origin, r.torus.frame.z),
            None => Axis::Along(glam::DVec3::Z),
        },
        Surface::Bspline(_) => Axis::Along(glam::DVec3::Z),
    }
}

/// A meridian in the half-plane `(ρ ≥ 0, h)` around the common axis.
#[derive(Clone, Copy, Debug)]
enum Meridian {
    /// Points `p + s·d`, `s ∈ [s0, s1]`.
    Line {
        p: DVec2,
        d: DVec2,
        s: [f64; 2],
    },
    Circle {
        c: DVec2,
        r: f64,
    },
}

fn meridian(s: &Surface, o: DVec3, z: DVec3) -> Meridian {
    let h = |p: DVec3| (p - o).dot(z);
    let inf = f64::INFINITY;
    match s {
        Surface::Plane(p) => Meridian::Line {
            p: DVec2::new(0.0, h(p.origin)),
            d: DVec2::X,
            s: [0.0, inf],
        },
        Surface::Cylinder(c) => Meridian::Line {
            p: DVec2::new(c.radius, 0.0),
            d: DVec2::Y,
            s: [-inf, inf],
        },
        Surface::Cone(c) => {
            let up = if opening(c).dot(z) > 0.0 { 1.0 } else { -1.0 };
            let (sa, ca) = c.half_angle.abs().sin_cos();
            Meridian::Line {
                p: DVec2::new(0.0, h(c.apex())),
                d: DVec2::new(sa, up * ca),
                s: [0.0, inf],
            }
        }
        Surface::Sphere(sp) => Meridian::Circle {
            c: DVec2::new(0.0, h(sp.frame.origin)),
            r: sp.radius,
        },
        Surface::Torus(t) => Meridian::Circle {
            c: DVec2::new(t.major, h(t.frame.origin)),
            r: t.minor,
        },
        Surface::Sweep(x) if x.revolved().is_some() => {
            let t = x.revolved().expect("just seen").torus;
            Meridian::Circle {
                c: DVec2::new(t.major, h(t.frame.origin)),
                r: t.minor,
            }
        }
        // Not a surface of revolution (see `axis_of`): an empty meridian.
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => Meridian::Line {
            p: DVec2::ZERO,
            d: DVec2::X,
            s: [0.0, -1.0],
        },
    }
}

/// Intersections of two meridians: points and whether the curves are
/// tangent there.
fn meridian_points(m: Meridian, n: Meridian) -> Vec<(DVec2, bool)> {
    let lin = tol::LINEAR;
    let in_range = |s: f64, r: [f64; 2]| s >= r[0] - lin && s <= r[1] + lin;
    match (m, n) {
        (Meridian::Line { p, d, s }, Meridian::Line { p: q, d: e, s: t }) => {
            let den = d.perp_dot(e);
            if den.abs() <= tol::ANGULAR {
                return Vec::new();
            }
            let w = q - p;
            let a = w.perp_dot(e) / den;
            let b = w.perp_dot(d) / den;
            if in_range(a, s) && in_range(b, t) {
                vec![(p + d * a.max(s[0]), false)]
            } else {
                Vec::new()
            }
        }
        (Meridian::Line { p, d, s }, Meridian::Circle { c, r })
        | (Meridian::Circle { c, r }, Meridian::Line { p, d, s }) => {
            let s0 = (c - p).dot(d);
            let foot = p + d * s0;
            let dist = foot.distance(c);
            if dist > r + lin {
                return Vec::new();
            }
            if (dist - r).abs() <= lin {
                return if in_range(s0, s) {
                    vec![(foot, true)]
                } else {
                    Vec::new()
                };
            }
            let half = (r * r - dist * dist).max(0.0).sqrt();
            [s0 - half, s0 + half]
                .into_iter()
                .filter(|&x| in_range(x, s))
                .map(|x| (p + d * x.clamp(s[0], s[1]), false))
                .collect()
        }
        (Meridian::Circle { c, r }, Meridian::Circle { c: e, r: q }) => {
            let dc = c.distance(e);
            if dc <= lin {
                return Vec::new();
            }
            if dc > r + q + lin || dc < (r - q).abs() - lin {
                return Vec::new();
            }
            let u = (e - c) / dc;
            if (dc - (r + q)).abs() <= lin {
                return vec![(c + u * r, true)];
            }
            if (dc - (r - q).abs()).abs() <= lin {
                let side = if r >= q { 1.0 } else { -1.0 };
                return vec![(c + u * (r * side), true)];
            }
            // Radical line.
            let x = (dc * dc + r * r - q * q) / (2.0 * dc);
            let y = (r * r - x * x).max(0.0).sqrt();
            let base = c + u * x;
            vec![(base + u.perp() * y, false), (base - u.perp() * y, false)]
        }
    }
}

/// Coaxial surfaces of revolution (including a plane perpendicular to the
/// axis and any sphere centred on it): circles of latitude. A swept fillet
/// turned about the axis counts with its whole tube
/// ([`super::ssi_revolved`] keeps what lies on it).
pub(super) fn coaxial(a: &Surface, b: &Surface) -> Option<Analytic> {
    let free = |s: &Surface| match s {
        Surface::Extrusion(_) | Surface::Bspline(_) => true,
        Surface::Sweep(x) => x.revolved().is_none(),
        _ => false,
    };
    if free(a) || free(b) {
        // Not surfaces of revolution.
        return None;
    }
    let on =
        |o: DVec3, z: DVec3, p: DVec3| (p - o).reject_from_normalized(z).length() <= tol::LINEAR;
    let (o, z) = match (axis_of(a), axis_of(b)) {
        (Axis::Fixed(o, z), Axis::Fixed(p, w)) => {
            (parallel(z, w) && on(o, z, p)).then_some((o, z))?
        }
        (Axis::Fixed(o, z), Axis::Through(c)) | (Axis::Through(c), Axis::Fixed(o, z)) => {
            on(o, z, c).then_some((o, z))?
        }
        (Axis::Fixed(o, z), Axis::Along(n)) | (Axis::Along(n), Axis::Fixed(o, z)) => {
            parallel(z, n).then_some((o, z))?
        }
        (Axis::Through(c), Axis::Through(d)) => {
            let w = d - c;
            if w.length() <= tol::LINEAR {
                // Concentric spheres of different radii.
                return Some(Analytic::default());
            }
            (c, w.normalize())
        }
        (Axis::Through(c), Axis::Along(n)) | (Axis::Along(n), Axis::Through(c)) => (c, n),
        (Axis::Along(_), Axis::Along(_)) => return None,
    };
    let mut out = Analytic::default();
    for (q, tangent) in meridian_points(meridian(a, o, z), meridian(b, o, z)) {
        if q.x < -tol::LINEAR {
            continue;
        }
        let center = o + z * q.y;
        if q.x <= tol::LINEAR {
            // On the axis: a single point (the circle shrinks to it).
            out.point(center, PointKind::Isolated);
        } else {
            let contact = if tangent {
                Contact::Tangent
            } else {
                Contact::Transversal
            };
            out.circle(center, z, q.x, contact);
        }
    }
    Some(out)
}

// --- Planes ---------------------------------------------------------------

fn plane_plane(p: &Plane, q: &Plane) -> Analytic {
    let mut out = Analytic::default();
    let (n, m) = (p.normal(), q.normal());
    if parallel(n, m) {
        return out;
    }
    let across = n.cross(m);
    let dir = across.normalize();
    // The point of the line closest to p.origin: from there within p, square
    // to the line, until q is met. Written with the cross product: 1 − (n·m)²
    // keeps no digits for planes at 1e-5 rad.
    let reach = (q.origin - p.origin).dot(m) / across.length_squared();
    let origin = p.origin + across.cross(n) * reach;
    out.line(
        origin,
        dir,
        [f64::NEG_INFINITY, f64::INFINITY],
        Contact::Transversal,
    );
    out
}

fn plane_cylinder(p: &Plane, c: &Cylinder) -> Analytic {
    let mut out = Analytic::default();
    let n = p.normal();
    let z = c.frame.z;
    let s = n.dot(z);
    let all = [f64::NEG_INFINITY, f64::INFINITY];
    if s.abs() <= tol::ANGULAR {
        // Parallel to the axis: lines along it.
        let delta = (c.frame.origin - p.origin).dot(n);
        let foot = c.frame.origin - n * delta;
        let r = c.radius;
        if delta.abs() > r + tol::LINEAR {
            return out;
        }
        if (delta.abs() - r).abs() <= tol::LINEAR {
            let side = if delta > 0.0 { -1.0 } else { 1.0 };
            out.line(c.frame.origin + n * (side * r), z, all, Contact::Tangent);
            return out;
        }
        let w = n.cross(z).normalize();
        let half = (r * r - delta * delta).sqrt();
        out.line(foot - w * half, z, all, Contact::Transversal);
        out.line(foot + w * half, z, all, Contact::Transversal);
        return out;
    }
    if let Some(e) = plane_cylinder_ellipse(p, c) {
        out.ellipse(e);
    }
    out
}

/// The ellipse of an oblique plane (not parallel to the axis) and a
/// cylinder; a circle-shaped ellipse when perpendicular.
fn plane_cylinder_ellipse(p: &Plane, c: &Cylinder) -> Option<Ellipse> {
    let n = p.normal();
    let z = c.frame.z;
    let s = n.dot(z);
    let t = (p.origin - c.frame.origin).dot(n) / s;
    let center = c.frame.origin + z * t;
    let m = n.cross(z);
    let minor = if m.length() <= tol::ANGULAR {
        any_perp(z)
    } else {
        m.normalize()
    };
    let major = minor.cross(n).normalize();
    Some(Ellipse {
        center,
        x: major,
        y: n.cross(major),
        a: c.radius / s.abs(),
        b: c.radius,
    })
}

fn plane_cone(p: &Plane, k: &Cone) -> Option<Analytic> {
    let mut out = Analytic::default();
    let n = p.normal();
    let zo = opening(k);
    let apex = k.apex();
    let (sa, ca) = k.half_angle.abs().sin_cos();
    let zn = zo.dot(n);
    let zp = zo - n * zn;
    let lp = zp.length();
    let off = (apex - p.origin).dot(n);
    if off.abs() <= tol::LINEAR {
        // Through the apex: generators in the plane (rays from the apex).
        let e1 = zp / lp;
        let e2 = n.cross(e1);
        let a = ca / lp;
        if a > 1.0 + tol::ANGULAR {
            out.point(apex, PointKind::Isolated);
        } else if a >= 1.0 - tol::ANGULAR {
            out.line(apex, e1, [0.0, f64::INFINITY], Contact::Tangent);
            out.point(apex, PointKind::Junction);
        } else {
            let b = (1.0 - a * a).sqrt();
            out.line(
                apex,
                e1 * a + e2 * b,
                [0.0, f64::INFINITY],
                Contact::Transversal,
            );
            out.line(
                apex,
                e1 * a - e2 * b,
                [0.0, f64::INFINITY],
                Contact::Transversal,
            );
            out.point(apex, PointKind::Junction);
        }
        return Some(out);
    }
    // A generator parallel to the plane exists when cos α ≤ |Zp|: parabola
    // or hyperbola, traced by the general method.
    if ca - lp <= tol::ANGULAR {
        return None;
    }
    // Ellipse: in the meridian plane through the axis and the normal, the
    // trace of the plane meets the two generator lines at the major axis
    // ends.
    // Radial direction of the tilt, perpendicular to the axis.
    let ex = (n - zo * zn) / lp;
    let n2 = DVec2::new(n.dot(ex), zn);
    let c = (p.origin - apex).dot(n);
    let g1 = DVec2::new(sa, ca);
    let g2 = DVec2::new(-sa, ca);
    let (d1, d2) = (n2.dot(g1), n2.dot(g2));
    let (s1, s2) = (c / d1, c / d2);
    if !(s1 > 0.0 && s2 > 0.0) {
        // On the other nappe of the double cone.
        return Some(out);
    }
    let (a1, a2) = (g1 * s1, g2 * s2);
    let mid = 0.5 * (a1 + a2);
    let axis2 = a2 - a1;
    let semi_a = 0.5 * axis2.length();
    let rho = mid.y * sa / ca;
    let semi_b = (rho * rho - mid.x * mid.x).max(0.0).sqrt();
    let to3 = |v: DVec2| ex * v.x + zo * v.y;
    let x = to3(axis2).normalize();
    let center = apex + to3(mid);
    if semi_b <= tol::LINEAR {
        return None;
    }
    out.ellipse(Ellipse {
        center,
        x,
        y: n.cross(x),
        a: semi_a,
        b: semi_b,
    });
    Some(out)
}

fn plane_torus(p: &Plane, t: &Torus) -> Option<Analytic> {
    let mut out = Analytic::default();
    let n = p.normal();
    let z = t.frame.z;
    let o = t.frame.origin;
    if (o - p.origin).dot(n).abs() > tol::LINEAR {
        return None;
    }
    let (big, small) = (t.major, t.minor);
    let nz = n.dot(z).abs();
    if nz <= tol::ANGULAR {
        // The plane contains the axis: two tube circles.
        let w = n.cross(z).normalize();
        out.circle_axes(o + w * big, w, z, small, Contact::Transversal);
        out.circle_axes(o - w * big, -w, z, small, Contact::Transversal);
        return Some(out);
    }
    let villarceau = (1.0 - (small / big).powi(2)).sqrt();
    if (nz - villarceau).abs() <= tol::ANGULAR {
        // A bitangent plane: the two Villarceau circles, of radius R,
        // centred at ±r along the plane's trace in the equator, crossing at
        // the two points of tangency.
        let h = n.cross(z).normalize();
        let k = n.cross(h);
        out.circle_axes(o + h * small, h, k, big, Contact::Transversal);
        out.circle_axes(o - h * small, h, k, big, Contact::Transversal);
        let d = (big * big - small * small).sqrt();
        out.point(o + k * d, PointKind::Junction);
        out.point(o - k * d, PointKind::Junction);
        return Some(out);
    }
    None
}

// --- Cylinders and cones ----------------------------------------------------

fn cylinder_cylinder(c: &Cylinder, d: &Cylinder) -> Option<Analytic> {
    let mut out = Analytic::default();
    let (z, w) = (c.frame.z, d.frame.z);
    if parallel(z, w) {
        // Parallel axes: lines; circles of the cross-section.
        let base = c.frame.origin;
        let e1 = c.frame.x;
        let e2 = c.frame.y;
        let q = d.frame.origin - base;
        let cc = DVec2::ZERO;
        let dc = DVec2::new(q.dot(e1), q.dot(e2));
        let pts = meridian_points(
            Meridian::Circle { c: cc, r: c.radius },
            Meridian::Circle { c: dc, r: d.radius },
        );
        for (p, tangent) in pts {
            let origin = base + e1 * p.x + e2 * p.y;
            let contact = if tangent {
                Contact::Tangent
            } else {
                Contact::Transversal
            };
            out.line(origin, z, [f64::NEG_INFINITY, f64::INFINITY], contact);
        }
        return Some(out);
    }
    // Equal radii and intersecting axes: two planar ellipses.
    let m = z.cross(w);
    let ml = m.length();
    let gap = (d.frame.origin - c.frame.origin).dot(m / ml);
    if gap.abs() <= tol::LINEAR && (c.radius - d.radius).abs() <= tol::LINEAR {
        // The crossing point of the axes.
        let dd = d.frame.origin - c.frame.origin;
        let s = dd.cross(w).dot(m) / (ml * ml);
        let o = c.frame.origin + z * s;
        for normal in [(z - w).normalize(), (z + w).normalize()] {
            let plane = Plane {
                origin: o,
                x: any_perp(normal),
                y: normal.cross(any_perp(normal)),
            };
            if let Some(e) = plane_cylinder_ellipse(&plane, c) {
                out.ellipse(e);
            }
        }
        let mh = m / ml;
        out.point(o + mh * c.radius, PointKind::Junction);
        out.point(o - mh * c.radius, PointKind::Junction);
        return Some(out);
    }
    None
}

fn cone_cone(c: &Cone, d: &Cone) -> Option<Analytic> {
    let apex = c.apex();
    if apex.distance(d.apex()) > tol::LINEAR {
        return None;
    }
    // Common apex: rays whose directions w make the half-angles with both
    // opening directions (two small circles of the unit sphere).
    let mut out = Analytic::default();
    let (z1, z2) = (opening(c), opening(d));
    let (a1, a2) = (c.half_angle.abs(), d.half_angle.abs());
    let psi = z1.dot(z2).clamp(-1.0, 1.0).acos();
    let inf = [0.0, f64::INFINITY];
    if psi > a1 + a2 + tol::ANGULAR || psi < (a1 - a2).abs() - tol::ANGULAR {
        out.point(apex, PointKind::Isolated);
        return Some(out);
    }
    let cz = z1.dot(z2);
    let det = 1.0 - cz * cz;
    let lam = (a1.cos() - cz * a2.cos()) / det;
    let mu = (a2.cos() - cz * a1.cos()) / det;
    let base = z1 * lam + z2 * mu;
    let m = z1.cross(z2).normalize();
    let tangent =
        (psi - (a1 + a2)).abs() <= tol::ANGULAR || (psi - (a1 - a2).abs()).abs() <= tol::ANGULAR;
    if tangent {
        out.line(apex, base.normalize(), inf, Contact::Tangent);
    } else {
        let nu = (1.0 - base.length_squared()).max(0.0).sqrt();
        out.line(apex, base + m * nu, inf, Contact::Transversal);
        out.line(apex, base - m * nu, inf, Contact::Transversal);
    }
    out.point(apex, PointKind::Junction);
    Some(out)
}

fn sphere_torus(s: &Sphere, t: &Torus) -> Option<Analytic> {
    // A sphere of the tube's radius centred on the core circle touches the
    // torus along that tube circle (and nowhere else: it is one of the
    // spheres whose envelope the torus is).
    let l = t.frame.to_local(s.frame.origin);
    let rho = l.x.hypot(l.y);
    if (rho - t.major).abs() <= tol::LINEAR
        && l.z.abs() <= tol::LINEAR
        && (s.radius - t.minor).abs() <= tol::LINEAR
    {
        let mut out = Analytic::default();
        let e = (t.frame.x * l.x + t.frame.y * l.y) / rho;
        out.circle_axes(
            t.frame.origin + e * t.major,
            e,
            t.frame.z,
            t.minor,
            Contact::Tangent,
        );
        return Some(out);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meridian_circle_tangencies() {
        let a = Meridian::Circle {
            c: DVec2::ZERO,
            r: 2.0,
        };
        let b = Meridian::Circle {
            c: DVec2::new(3.0, 0.0),
            r: 1.0,
        };
        let p = meridian_points(a, b);
        assert_eq!(p.len(), 1);
        assert!(p[0].1);
        let b = Meridian::Circle {
            c: DVec2::new(1.0, 0.0),
            r: 1.0,
        };
        let p = meridian_points(a, b);
        assert_eq!(p.len(), 1);
        assert!(p[0].1 && (p[0].0 - DVec2::new(2.0, 0.0)).length() < 1e-12);
        let b = Meridian::Circle {
            c: DVec2::new(1.0, 0.0),
            r: 2.0,
        };
        assert_eq!(meridian_points(a, b).len(), 2);
    }

    #[test]
    fn any_perp_is_perpendicular() {
        for z in [DVec3::X, DVec3::Y, DVec3::Z, DVec3::new(0.6, 0.0, 0.8)] {
            let x = any_perp(z);
            assert!(x.dot(z).abs() < 1e-15 && (x.length() - 1.0).abs() < 1e-15);
        }
    }
}
