// SPDX-License-Identifier: AGPL-3.0-or-later
//! General surface / surface intersection by subdivision, boundary seeding
//! and marching (docs/design/intersections.md §5).
//!
//! The parameter domain of one surface `S` (clipped to the region) is
//! subdivided. With `f(u, v)` = signed distance of `S(u, v)` to the other
//! surface `O` (1-Lipschitz in space), a cell is
//!
//! - **empty** when `|f(centre)|` exceeds the radius of a ball containing the
//!   patch (no point of the patch can be on `O`), or the ball misses the
//!   region;
//! - **regular** when the normal cone of the patch and the normal cone of `O`
//!   near it are disjoint (also after flipping one): then `S` and `O` are
//!   nowhere tangent over the patch, so no intersection component is a closed
//!   loop inside the cell — every component through the cell crosses its
//!   boundary. The boundary consists of iso-parameter lines and circles, and
//!   their intersections with `O` (the complete curve / surface layer) give a
//!   seed on every component;
//! - **critical** otherwise, once small: near a tangency of the surfaces.
//!   There the tangent points are solved for (Newton on `∇f = 0`), and a
//!   small grid of sign tests seeds loops smaller than the cell.
//!
//! Every seed is traced in both directions ([`Tracer`]); seeds already on a
//! traced branch are skipped. Tangent points are junctions (branches end
//! there) or isolated touching points.

use super::curve_surface::curve_surface_in;
use super::implicit::signed_to;
use super::marched::{
    normal_sine, on_patch, refine_point, segment_distance, tangent_at, End, MarchedCurve, Tracer,
};
use super::{signed_distance, Aabb, IsectError, IsectPoint, KnownContact, PointKind};
use crate::curve::{Circle, Curve, Line};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Most cells of one subdivision.
const MAX_CELLS: usize = 400_000;
/// Deepest subdivision level.
const MAX_DEPTH: u32 = 16;

#[derive(Clone, Copy, Debug)]
struct Cell {
    u: [f64; 2],
    v: [f64; 2],
    depth: u32,
}

impl Cell {
    fn centre(&self) -> DVec2 {
        DVec2::new(0.5 * (self.u[0] + self.u[1]), 0.5 * (self.v[0] + self.v[1]))
    }
}

/// Characteristic size of a surface (for steps and the smallest cell).
fn size(s: &Surface) -> f64 {
    match s {
        Surface::Plane(_) => f64::INFINITY,
        Surface::Cylinder(c) => c.radius,
        Surface::Cone(c) => c.radius.max(1.0),
        Surface::Sphere(s) => s.radius,
        Surface::Torus(t) => t.minor.min(t.major - t.minor),
        Surface::Extrusion(x) => x.min_radius(),
        Surface::Sweep(x) => x.min_radius(),
        Surface::Bspline(x) => x.min_radius(),
    }
}

/// Rank for the choice of the subdivided surface: bounded surfaces first. A
/// B-spline surface comes before all: it is bounded, and the signed distance
/// to the other surface is then the cheap closed form, not a projection.
fn rank(s: &Surface) -> u32 {
    match s {
        Surface::Bspline(_) => 0,
        Surface::Sphere(_) | Surface::Torus(_) => 1,
        Surface::Cylinder(_) | Surface::Cone(_) => 2,
        Surface::Plane(_) | Surface::Extrusion(_) | Surface::Sweep(_) => 3,
    }
}

/// The parameter rectangle of `s` that can reach the region (`None`: none).
fn domain_in(s: &Surface, region: &Aabb) -> Option<([f64; 2], [f64; 2])> {
    let corners: Vec<DVec3> = (0..8)
        .map(|k| {
            DVec3::new(
                if k & 1 == 0 {
                    region.min.x
                } else {
                    region.max.x
                },
                if k & 2 == 0 {
                    region.min.y
                } else {
                    region.max.y
                },
                if k & 4 == 0 {
                    region.min.z
                } else {
                    region.max.z
                },
            )
        })
        .collect();
    let span = |f: &dyn Fn(DVec3) -> f64| {
        corners
            .iter()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |m, &p| {
                [m[0].min(f(p)), m[1].max(f(p))]
            })
    };
    match s {
        Surface::Plane(p) => Some((
            span(&|q| (q - p.origin).dot(p.x)),
            span(&|q| (q - p.origin).dot(p.y)),
        )),
        Surface::Cylinder(c) => Some(([0.0, TAU], span(&|q| c.frame.to_local(q).z))),
        Surface::Cone(c) => {
            let v = span(&|q| c.frame.to_local(q).z);
            let apex = c.apex_v();
            let v = if c.half_angle > 0.0 {
                [v[0].max(apex), v[1]]
            } else {
                [v[0], v[1].min(apex)]
            };
            (v[0] < v[1]).then_some(([0.0, TAU], v))
        }
        Surface::Sphere(_) => Some(([0.0, TAU], [-FRAC_PI_2, FRAC_PI_2])),
        Surface::Torus(_) => Some(([0.0, TAU], [0.0, TAU])),
        Surface::Extrusion(x) => Some((x.domain(), span(&|q| x.height(q)))),
        Surface::Sweep(x) => Some(([0.0, x.period()], [0.0, 1.0])),
        Surface::Bspline(x) => {
            let [u, v] = x.domain();
            Some((u, v))
        }
    }
}

/// Largest `cos v` over `[v0, v1]`.
fn max_cos(v: [f64; 2]) -> f64 {
    let wrapped = |x: f64| x - TAU * (x / TAU).round();
    // cos is largest at the multiple of 2π nearest to the interval.
    let k = (0.5 * (v[0] + v[1]) / TAU).round() * TAU;
    if v[0] <= k && k <= v[1] {
        1.0
    } else {
        wrapped(v[0]).cos().max(wrapped(v[1]).cos())
    }
}

/// Largest `|cos v|` over `[v0, v1]` (`−cos v = cos(v + π)`).
fn max_abs_cos(v: [f64; 2]) -> f64 {
    max_cos(v).max(max_cos([v[0] + PI, v[1] + PI]))
}

/// Radius of a ball around `S(centre)` containing the patch, and the
/// half-angle of a cone containing its normals.
fn patch_bounds(s: &Surface, c: &Cell) -> (f64, f64) {
    let hu = 0.5 * (c.u[1] - c.u[0]);
    let hv = 0.5 * (c.v[1] - c.v[0]);
    match s {
        Surface::Plane(_) => (hu.hypot(hv), 0.0),
        Surface::Cylinder(k) => (k.radius * hu + hv, hu),
        Surface::Cone(k) => {
            let r = k.radius_at(c.v[0]).abs().max(k.radius_at(c.v[1]).abs());
            let sec = 1.0 / k.half_angle.cos();
            (r * hu + sec * hv, hu * k.half_angle.cos())
        }
        Surface::Sphere(k) => {
            let ma = max_abs_cos(c.v);
            (k.radius * (ma * hu + hv), ma * hu + hv)
        }
        Surface::Torus(k) => {
            // |∂P/∂u| = R + r cos v (largest at the largest cos v); the
            // normal turns with u at the rate |cos v|.
            let mc = max_cos(c.v);
            let ma = max_abs_cos(c.v);
            ((k.major + k.minor * mc) * hu + k.minor * hv, ma * hu + hv)
        }
        // No bound from the parameters alone: the whole turn.
        Surface::Extrusion(_) | Surface::Sweep(_) => (f64::INFINITY, PI),
        Surface::Bspline(k) => {
            // The point moves at most at the speed bound along each
            // parameter, and the normal turns at most at the largest
            // curvature of the patch (`0.5 / min_radius_in`) per unit length
            // (doubled).
            let [su, sv] = k.speed_bounds();
            let rad = su * hu + sv * hv;
            (rad, (rad / k.min_radius_in(c.u, c.v)).min(PI))
        }
    }
}

/// Half-angle of a cone containing the normals of `o` within distance
/// `delta` of its point `q` at `uv` (from the reach of the surface).
fn other_cone(o: &Surface, uv: DVec2, q: DVec3, delta: f64) -> f64 {
    let from_reach = |tau: f64| {
        if delta >= 2.0 * tau {
            PI
        } else {
            (FRAC_PI_2 * delta / tau).min(PI)
        }
    };
    match o {
        Surface::Plane(_) => 0.0,
        Surface::Cylinder(c) => from_reach(c.radius),
        Surface::Sphere(s) => from_reach(s.radius),
        Surface::Torus(t) => from_reach(t.minor.min(t.major - t.minor)),
        Surface::Cone(c) => {
            let l = c.frame.to_local(q);
            let rho = l.x.hypot(l.y) - delta;
            if rho <= 0.0 {
                PI
            } else {
                (FRAC_PI_2 * delta / rho * c.half_angle.cos()).min(PI)
            }
        }
        Surface::Extrusion(x) => from_reach(x.min_radius()),
        Surface::Sweep(x) => from_reach(x.min_radius()),
        Surface::Bspline(x) => from_reach(x.min_radius_near(uv, delta)),
    }
}

/// Largest normal curvature of the patch of `s` over the cell (`None` where
/// unbounded: at a cone apex).
fn curvature(s: &Surface, c: &Cell) -> Option<f64> {
    match s {
        Surface::Plane(_) => Some(0.0),
        Surface::Cylinder(k) => Some(1.0 / k.radius),
        Surface::Cone(k) => {
            let rho = k.radius_at(c.v[0]).abs().min(k.radius_at(c.v[1]).abs());
            let apex = k.apex_v();
            let through = (c.v[0] - apex) * (c.v[1] - apex) <= 0.0;
            (!through && rho > 0.0).then(|| 1.0 / (rho * k.half_angle.cos()))
        }
        Surface::Sphere(k) => Some(1.0 / k.radius),
        Surface::Torus(t) => Some(1.0 / t.minor.min(t.major - t.minor)),
        Surface::Extrusion(x) => Some(1.0 / x.min_radius()),
        Surface::Sweep(x) => Some(1.0 / x.min_radius()),
        Surface::Bspline(x) => Some(1.0 / x.min_radius_in(c.u, c.v)),
    }
}

/// Largest curvature of `o` within distance `r` of its point `q` at `uv`.
fn curvature_near(o: &Surface, uv: DVec2, q: DVec3, r: f64) -> Option<f64> {
    match o {
        Surface::Cone(k) => {
            let l = k.frame.to_local(q);
            let rho = l.x.hypot(l.y) - r;
            (rho > 0.0).then(|| 1.0 / (rho * k.half_angle.cos()))
        }
        Surface::Bspline(x) => Some(1.0 / x.min_radius_near(uv, r)),
        _ => curvature(
            o,
            &Cell {
                u: [0.0, 0.0],
                v: [0.0, 0.0],
                depth: 0,
            },
        ),
    }
}

/// Iso-parameter curve of `s`: `u` fixed (`fix_u`) or `v` fixed, over the
/// other parameter's range; returns the curve and its parameter range.
fn iso(s: &Surface, fix_u: bool, at: f64, range: [f64; 2]) -> Option<(Curve, [f64; 2])> {
    let radial = |f: &crate::geom::Frame, u: f64| f.x * u.cos() + f.y * u.sin();
    let circle = |center: DVec3, x: DVec3, y: DVec3, r: f64| {
        (r > tol::LINEAR).then_some(Curve::Circle(Circle {
            center,
            x,
            y,
            radius: r,
        }))
    };
    match s {
        Surface::Plane(p) => {
            let c = if fix_u {
                Line {
                    origin: p.origin + p.x * at,
                    dir: p.y,
                }
            } else {
                Line {
                    origin: p.origin + p.y * at,
                    dir: p.x,
                }
            };
            Some((Curve::Line(c), range))
        }
        Surface::Cylinder(c) => {
            let f = &c.frame;
            if fix_u {
                Some((
                    Curve::Line(Line {
                        origin: f.origin + radial(f, at) * c.radius,
                        dir: f.z,
                    }),
                    range,
                ))
            } else {
                Some((circle(f.origin + f.z * at, f.x, f.y, c.radius)?, range))
            }
        }
        Surface::Cone(c) => {
            let f = &c.frame;
            if fix_u {
                let e = radial(f, at);
                let k = c.half_angle.tan();
                let sec = (1.0 + k * k).sqrt();
                Some((
                    Curve::Line(Line {
                        origin: f.origin + e * c.radius,
                        dir: (e * k + f.z) / sec,
                    }),
                    [range[0] * sec, range[1] * sec],
                ))
            } else {
                Some((
                    circle(f.origin + f.z * at, f.x, f.y, c.radius_at(at))?,
                    range,
                ))
            }
        }
        Surface::Sphere(k) => {
            let f = &k.frame;
            if fix_u {
                Some((circle(f.origin, radial(f, at), f.z, k.radius)?, range))
            } else {
                let (sv, cv) = at.sin_cos();
                Some((
                    circle(f.origin + f.z * (k.radius * sv), f.x, f.y, k.radius * cv)?,
                    range,
                ))
            }
        }
        Surface::Torus(t) => {
            let f = &t.frame;
            if fix_u {
                let e = radial(f, at);
                Some((circle(f.origin + e * t.major, e, f.z, t.minor)?, range))
            } else {
                let (sv, cv) = at.sin_cos();
                Some((
                    circle(
                        f.origin + f.z * (t.minor * sv),
                        f.x,
                        f.y,
                        t.major + t.minor * cv,
                    )?,
                    range,
                ))
            }
        }
        // Extrusions never reach the general method (`ssi_extrusion`).
        Surface::Extrusion(_) | Surface::Sweep(_) => None,
        // The exact iso curve, a B-spline curve in space with the surface's
        // parameter (`iso(0, u)` runs along `v`).
        Surface::Bspline(k) => {
            let curve = k.iso(if fix_u { 0 } else { 1 }, at).ok()?;
            Some((Curve::Bspline(std::sync::Arc::new(curve)), range))
        }
    }
}

/// Gradient of `f(u, v) = d_O(S(u, v))` in the parameters.
fn grad(s: &Surface, o: &Surface, uv: DVec2) -> DVec2 {
    let p = s.eval(uv);
    // The gradient of the signed distance is the normal at the closest point.
    let n = o.normal(o.project(p));
    let [pu, pv] = s.d1(uv);
    DVec2::new(n.dot(pu), n.dot(pv))
}

/// A tangent point of `S` and `O` near `uv0`: Newton on `∇f = 0` with a
/// finite-difference Jacobian. Returns the parameters, `f` there and the
/// Hessian determinant relative to the Hessian's size (`> 0` extremum,
/// `< 0` saddle, near 0 degenerate).
fn tangent_point(s: &Surface, o: &Surface, uv0: DVec2, reach: f64) -> Option<(DVec2, f64, f64)> {
    let mut uv = uv0;
    let h = 1e-6;
    let mut det = 0.0;
    for _ in 0..16 {
        let g = grad(s, o, uv);
        let gu = (grad(s, o, uv + DVec2::X * h) - grad(s, o, uv - DVec2::X * h)) / (2.0 * h);
        let gv = (grad(s, o, uv + DVec2::Y * h) - grad(s, o, uv - DVec2::Y * h)) / (2.0 * h);
        // Jacobian columns gu, gv.
        let raw = gu.x * gv.y - gv.x * gu.y;
        let scale = gu.length_squared() + gv.length_squared();
        det = raw / scale.max(1e-300);
        if raw.abs() <= 1e-14 * scale.max(1e-300) {
            break;
        }
        let step = DVec2::new(g.x * gv.y - gv.x * g.y, gu.x * g.y - g.x * gu.y) / raw;
        let step = if step.length() > reach {
            step * (reach / step.length())
        } else {
            step
        };
        uv -= step;
        if !uv.is_finite() {
            return None;
        }
        if step.length() < 1e-13 {
            break;
        }
    }
    if uv.distance(uv0) > 4.0 * reach {
        return None;
    }
    let p = s.eval(uv);
    Some((uv, signed_distance(o, p), det))
}

pub(crate) struct General {
    pub curves: Vec<MarchedCurve>,
    pub points: Vec<IsectPoint>,
}

/// The general intersection of `a` and `b` inside `region`. The curves are
/// traced and kept on `march`: `[a, b]`, or the extrusions whose exact
/// B-spline forms `a` and `b` are (the same points). What lies in the tubes
/// round the `known` contacts is left out.
pub(crate) fn general(
    a: &Surface,
    b: &Surface,
    march: [&Surface; 2],
    region: &Aabb,
    known: &[KnownContact],
) -> Result<General, IsectError> {
    let left_out = |p: DVec3, ball: f64| known.iter().any(|k| k.holds(p, ball));
    // An extrusion is only the other surface of a subdivided B-spline
    // surface (its signed distance and projection are exact).
    let with_bspline = matches!(a, Surface::Bspline(_)) || matches!(b, Surface::Bspline(_));
    match (a, b) {
        (Surface::Extrusion(x), _) | (_, Surface::Extrusion(x)) if !with_bspline => {
            return Err(IsectError::Uncertain {
                reason: "extruded spline faces are intersected in closed form only",
                near: x.frame.origin,
            });
        }
        _ => {}
    }
    // Subdivide the better-bounded surface.
    let swap = rank(b) < rank(a) || (rank(b) == rank(a) && size(b) < size(a));
    let (s, o) = if swap { (b, a) } else { (a, b) };
    let mut out = General {
        curves: Vec::new(),
        points: Vec::new(),
    };
    let Some((du, dv)) = domain_in(s, region) else {
        return Ok(out);
    };
    let diag = region.diagonal().max(tol::LINEAR);
    let scale = size(s).min(size(o)).min(diag);
    let rho_min = 2e-3 * scale;
    let h_max = (0.05 * scale).min(diag / 16.0).max(1e3 * tol::LINEAR);

    // Initial grid: roughly square cells in space.
    let (pu, _) = patch_bounds(
        s,
        &Cell {
            u: du,
            v: [dv[0], dv[0]],
            depth: 0,
        },
    );
    let (pv, _) = patch_bounds(
        s,
        &Cell {
            u: [du[0], du[0]],
            v: dv,
            depth: 0,
        },
    );
    let nu = if matches!(s, Surface::Plane(_)) { 4 } else { 8 };
    let nv = ((pv / pu.max(1e-300)) * nu as f64).round().clamp(2.0, 64.0) as usize;
    let mut stack: Vec<Cell> = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let fu = |k: usize| du[0] + (du[1] - du[0]) * k as f64 / nu as f64;
            let fv = |k: usize| dv[0] + (dv[1] - dv[0]) * k as f64 / nv as f64;
            stack.push(Cell {
                u: [fu(i), fu(i + 1)],
                v: [fv(j), fv(j + 1)],
                depth: 0,
            });
        }
    }
    let mut regular = Vec::new();
    let mut critical = Vec::new();
    let mut count = 0usize;
    while let Some(c) = stack.pop() {
        count += 1;
        if crate::interrupt::poll() {
            return Err(IsectError::Stopped);
        }
        if count > MAX_CELLS {
            return Err(IsectError::Uncertain {
                reason: "subdivision of the surface pair too deep",
                near: s.eval(c.centre()),
            });
        }
        let p = s.eval(c.centre());
        let (rad, cone_s) = patch_bounds(s, &c);
        if region.distance(p) > rad {
            continue;
        }
        // The foot on a free-form surface gives the distance as well.
        let foot = match o {
            Surface::Bspline(b) => Some((b, b.project(p))),
            _ => None,
        };
        let f = match foot {
            Some((b, uv)) => signed_to(b, uv, p),
            None => signed_distance(o, p),
        };
        if f.abs() > rad + tol::LINEAR || left_out(p, rad) {
            continue;
        }
        let quv = foot.map_or_else(|| o.project(p), |x| x.1);
        let q = o.eval(quv);
        let ns = s.normal(c.centre());
        let no = o.normal(quv);
        // Second-order exclusion: over the patch, f deviates from f(centre)
        // by at most sin φ·r (tilt between the normals) plus the bending of
        // both surfaces (κ r² / 2 each, the distance function of O bending
        // at most 2κ_O this close to O).
        if let (Some(ks), Some(ko)) = (curvature(s, &c), curvature_near(o, quv, q, f.abs() + rad)) {
            if rad * ks < 0.5 && (f.abs() + rad) * ko < 0.5 {
                let bound = ns.cross(no).length() * rad + (0.5 * ks + ko) * rad * rad;
                if f.abs() > bound + tol::LINEAR {
                    continue;
                }
            }
        }
        let cone_o = other_cone(o, quv, q, 2.0 * rad + 2.0 * tol::LINEAR);
        let phi = ns.dot(no).clamp(-1.0, 1.0).acos();
        let sum = cone_s + cone_o;
        if phi > sum && PI - phi > sum {
            regular.push(c);
        } else if rad > rho_min && c.depth < MAX_DEPTH {
            let m = c.centre();
            for (u, v) in [
                ([c.u[0], m.x], [c.v[0], m.y]),
                ([m.x, c.u[1]], [c.v[0], m.y]),
                ([c.u[0], m.x], [m.y, c.v[1]]),
                ([m.x, c.u[1]], [m.y, c.v[1]]),
            ] {
                stack.push(Cell {
                    u,
                    v,
                    depth: c.depth + 1,
                });
            }
        } else {
            critical.push(c);
        }
    }

    // Tangent points (junctions or isolated contacts) and the cone apexes.
    let mut tangents: Vec<(DVec3, f64)> = Vec::new();
    let add_tangent = |p: DVec3, det: f64, list: &mut Vec<(DVec3, f64)>| {
        if !list.iter().any(|(q, _)| q.distance(p) <= 10.0 * rho_min) {
            list.push((p, det));
        }
    };
    for surf in [s, o] {
        if let Surface::Cone(k) = surf {
            let other = if std::ptr::eq(surf, s) { o } else { s };
            let apex = k.apex();
            if signed_distance(other, apex).abs() <= tol::LINEAR && region.contains(apex, 0.0) {
                add_tangent(apex, -1.0, &mut tangents);
            }
        }
    }
    // Seeds, with the radius of the regular cell whose side gave them (0
    // for the seeds of critical cells).
    let mut seeds: Vec<(DVec3, f64)> = Vec::new();
    for c in &critical {
        let reach = (c.u[1] - c.u[0]).max(c.v[1] - c.v[0]);
        if let Some((uv, f, det)) = tangent_point(s, o, c.centre(), reach) {
            let p = s.eval(uv);
            // A converged critical point of f on O: the normals are parallel.
            if f.abs() <= tol::LINEAR
                && normal_sine(s, o, p) <= 1e-6
                && region.contains(p, 0.0)
                && !left_out(p, 0.0)
            {
                // A tangent point with a flat Hessian is part of a tangency
                // along a curve, which only the closed forms handle.
                if det.abs() < 1e-6 && !is_apex(s, o, p) {
                    return Err(IsectError::Uncertain {
                        reason: "surfaces tangent along a curve (not an analytic case)",
                        near: p,
                    });
                }
                add_tangent(p, det, &mut tangents);
            }
        }
        // Sign changes on a small grid: seeds of loops inside the cell.
        let n = 4;
        let at = |i: usize, j: usize| {
            DVec2::new(
                c.u[0] + (c.u[1] - c.u[0]) * i as f64 / n as f64,
                c.v[0] + (c.v[1] - c.v[0]) * j as f64 / n as f64,
            )
        };
        let fv = |uv: DVec2| signed_distance(o, s.eval(uv));
        for i in 0..=n {
            for j in 0..=n {
                for (di, dj) in [(1, 0), (0, 1)] {
                    if i + di > n || j + dj > n {
                        continue;
                    }
                    let (x, y) = (at(i, j), at(i + di, j + dj));
                    let (fx, fy) = (fv(x), fv(y));
                    if (fx < 0.0) != (fy < 0.0) {
                        let r = super::poly::bisect(|t| fv(x.lerp(y, t)), 0.0, 1.0, fx);
                        seeds.push((s.eval(x.lerp(y, r)), 0.0));
                    }
                }
            }
        }
    }
    // Seeds on the boundaries of the regular cells (each side once; sides
    // far from O are skipped by the Lipschitz bound of the side's ball).
    let mut done: std::collections::HashSet<(bool, u64, u64, u64)> = Default::default();
    for c in &regular {
        let (rad, _) = patch_bounds(s, c);
        for (fix_u, at, range) in [
            (true, c.u[0], c.v),
            (true, c.u[1], c.v),
            (false, c.v[0], c.u),
            (false, c.v[1], c.u),
        ] {
            let Some((curve, r)) = iso(s, fix_u, at, range) else {
                continue;
            };
            if r[1] - r[0] <= 0.0 {
                continue;
            }
            if !done.insert((fix_u, at.to_bits(), range[0].to_bits(), range[1].to_bits())) {
                continue;
            }
            let tm = 0.5 * (r[0] + r[1]);
            // The speed over the side only (an iso-curve of a dense
            // B-spline surface has thousands of spans).
            let reach =
                super::curve_surface::speed_bound_in(&curve, r[0], r[1]) * 0.5 * (r[1] - r[0]);
            if signed_distance(o, curve.eval(tm)).abs() > reach + tol::LINEAR {
                continue;
            }
            let res = curve_surface_in(&curve, r[0], r[1], o)?;
            if let Some(on) = res.on_surface {
                for k in 0..=4 {
                    seeds.push((curve.eval(on[0] + (on[1] - on[0]) * k as f64 / 4.0), rad));
                }
            }
            seeds.extend(res.hits.iter().map(|h| (h.point, rad)));
        }
    }
    seeds.extend(edge_seeds(s, o, &regular, region));

    let junctions: Vec<DVec3> = tangents
        .iter()
        .filter(|(p, det)| *det < 0.0 || is_apex(s, o, *p))
        .map(|(p, _)| *p)
        .collect();
    let snap = 4.0 * rho_min;
    // The curves are marched on `march`: the surfaces themselves where `a`
    // or `b` is the B-spline form of an extrusion (same points).
    let [a, b] = march;
    let tracer = Tracer {
        a: a.clone(),
        b: b.clone(),
        region: *region,
        junctions: std::cell::RefCell::new(junctions),
        snap,
        h_max,
        h_max_far: (diag / 16.0).max(h_max),
        h_min: 10.0 * tol::LINEAR,
    };
    // Between two points of its skeleton a curve bends away from the chord, on
    // gently bent surfaces by more than the width that tells curves apart:
    // there the curve itself is asked.
    let dedupe = |p: DVec3, curves: &[MarchedCurve]| {
        let near = 0.02 * h_max + 10.0 * tol::LINEAR;
        curves.iter().any(|m| {
            let off = m.skeleton_distance(p);
            off <= near
                || off <= near + 2.0 * m.deviation && m.eval(m.project(p)).distance(p) <= near
        })
    };
    let mut met: Vec<Met> = Vec::new();
    for (seed, reach) in seeds {
        if left_out(seed, 0.0) {
            continue;
        }
        // A regular cell reaching out of the region may cross a curve only
        // outside it although the curve passes through the region between its
        // sides (a hyperbola of a hub cone through a blade's small end face).
        // Such a seed is followed within the cell's reach to where the curve
        // enters the region.
        let seed = if region.contains(seed, 0.0) {
            seed
        } else if reach > 0.0 && region.distance(seed) <= 2.0 * reach {
            match enter(&tracer, seed, 2.0 * reach, &mut met, &out.curves) {
                Some(p) => p,
                None => continue,
            }
        } else {
            continue;
        };
        if tracer
            .junctions
            .borrow()
            .iter()
            .any(|j| j.distance(seed) <= snap)
            || tangents
                .iter()
                .any(|(j, _)| j.distance(seed) <= 1e3 * tol::LINEAR)
        {
            continue;
        }
        let Some(seed) = refine_point(a, b, seed, None) else {
            continue;
        };
        if !on_patch(a, seed) || !on_patch(b, seed) || dedupe(seed, &out.curves) {
            continue;
        }
        let Some(t) = tangent_at(a, b, seed) else {
            continue;
        };
        let (fwd, end) = tracer.trace(seed, t)?;
        let curve = if end == End::Closed {
            MarchedCurve::from_points(a, b, fwd, End::Closed, End::Closed)
        } else {
            let (mut back, start) = tracer.trace(seed, -t)?;
            back.reverse();
            if start == End::Closed {
                // The backward trace went round the whole loop (the forward
                // one stopped at a place it then passed): keep the loop.
                MarchedCurve::from_points(a, b, back, End::Closed, End::Closed)
            } else {
                // Both traces start at the seed, unless one moved it onto
                // the edge of a patch: keep that one.
                if back.last() == Some(&seed) {
                    back.pop();
                    back.extend(fwd);
                } else {
                    back.extend(fwd.into_iter().skip(1));
                }
                MarchedCurve::from_points(a, b, back, start, end)
            }
        };
        if curve.points.len() >= 2 {
            out.curves.push(curve);
        }
    }

    // Junctions found while tracing.
    for m in &out.curves {
        for e in [m.start, m.end] {
            if let End::Point(p) = e {
                if !tangents.iter().any(|(q, _)| *q == p) {
                    tangents.push((p, -1.0));
                }
            }
        }
    }
    // Tangent points: junctions where branches end, isolated otherwise.
    for (p, det) in tangents {
        let used = out.curves.iter().any(|m| {
            matches!(m.start, End::Point(q) if q == p) || matches!(m.end, End::Point(q) if q == p)
        });
        let on_curve = out.curves.iter().any(|m| m.skeleton_distance(p) <= snap);
        if on_curve && !used {
            continue;
        }
        let _ = det;
        out.points.push(IsectPoint {
            point: p,
            uv_a: a.project(p),
            uv_b: b.project(p),
            kind: if used {
                PointKind::Junction
            } else {
                PointKind::Isolated
            },
        });
    }
    Ok(out)
}

/// Seeds where the edges of the patch `o` cross `s` in its `regular` cells, with
/// the cell's radius. A curve ends where `o` does: one that runs across a strip
/// narrower than the cell (the blunt nose of a thin wing on a wide body) has
/// both ends inside the cell and meets none of its sides.
fn edge_seeds(s: &Surface, o: &Surface, regular: &[Cell], region: &Aabb) -> Vec<(DVec3, f64)> {
    let Surface::Bspline(patch) = o else {
        return Vec::new();
    };
    if regular.is_empty() {
        return Vec::new();
    }
    let cells: Vec<(DVec3, f64)> = (regular.iter())
        .map(|c| (s.eval(c.centre()), patch_bounds(s, c).0))
        .collect();
    let widest = cells.iter().fold(0.0, |m: f64, c| m.max(c.1));
    let near = Aabb::new(
        region.min - DVec3::splat(2.0 * widest),
        region.max + DVec3::splat(2.0 * widest),
    );
    let domain = patch.domain();
    let mut out = Vec::new();
    for dir in (0..2).filter(|&dir| !patch.periodic()[dir]) {
        for at in domain[dir] {
            let Some((curve, range)) = iso(o, dir == 0, at, domain[1 - dir]) else {
                continue;
            };
            let Curve::Bspline(edge) = &curve else {
                continue;
            };
            let (lo, hi) = edge.bbox();
            let away = lo.cmpgt(near.max).any() || hi.cmplt(near.min).any();
            // An edge drawn together to a point has no direction to search in.
            if away || lo.distance(hi) <= tol::LINEAR {
                continue;
            }
            // Where an edge cannot be decided, the booleans say so when they
            // cross the face's edges with the other face.
            let Ok(found) = curve_surface_in(&curve, range[0], range[1], s) else {
                continue;
            };
            out.extend(found.hits.iter().filter_map(|h| {
                (cells.iter())
                    .find(|(centre, radius)| centre.distance(h.point) <= *radius)
                    .map(|(_, radius)| (h.point, *radius))
            }));
        }
    }
    out
}

/// A curve met from a seed outside the region: its branches within the
/// region grown by `reach`, both ways from the seed.
struct Met {
    branches: Vec<Vec<DVec3>>,
    reach: f64,
    /// Its points in the region are all on traced curves (once true, it
    /// stays true: curves are only added).
    covered: bool,
}

/// [`Tracer::enter`], remembering the curves it met. A seed on one of them,
/// followed in no wider a reach, follows a piece of it: when none of that curve
/// is in the region, or all of it that is lies on curves traced already, the
/// seed would enter the region nowhere or on a traced curve (where it is
/// skipped), and it is not followed again. Many seeds of the regular cells'
/// sides may lie on one curve (a cylinder face cut by a lofted shell), and each
/// would trace the whole of it.
fn enter(
    tracer: &Tracer,
    seed: DVec3,
    reach: f64,
    met: &mut Vec<Met>,
    curves: &[MarchedCurve],
) -> Option<DVec3> {
    let seed = refine_point(&tracer.a, &tracer.b, seed, None)?;
    let near = 0.02 * tracer.h_max + 10.0 * tol::LINEAR;
    let on = |pts: &[DVec3], p: DVec3| {
        pts.windows(2)
            .any(|w| segment_distance(p, w[0], w[1]) <= near)
    };
    for m in met.iter_mut() {
        if reach > m.reach || !m.branches.iter().any(|b| on(b, seed)) {
            continue;
        }
        if !m.covered {
            m.covered = m.branches.iter().flatten().all(|&p| {
                !tracer.region.contains(p, 0.0)
                    || curves.iter().any(|c| c.skeleton_distance(p) <= near)
            });
        }
        if m.covered {
            return None;
        }
    }
    let t = tangent_at(&tracer.a, &tracer.b, seed)?;
    let wide = Tracer {
        a: tracer.a.clone(),
        b: tracer.b.clone(),
        region: Aabb::new(
            tracer.region.min - DVec3::splat(reach),
            tracer.region.max + DVec3::splat(reach),
        ),
        junctions: tracer.junctions.clone(),
        snap: tracer.snap,
        h_max: tracer.h_max,
        h_max_far: tracer.h_max_far,
        h_min: tracer.h_min,
    };
    let mut branches = Vec::new();
    let mut found = None;
    let mut failed = false;
    for d in [t, -t] {
        let Ok((pts, end)) = wide.trace(seed, d) else {
            failed = true;
            continue;
        };
        if found.is_none() {
            found = pts
                .iter()
                .copied()
                .find(|&p| tracer.region.contains(p, 0.0));
        }
        let closed = end == End::Closed;
        branches.push(pts);
        // A closed branch is the whole curve.
        if closed {
            break;
        }
    }
    // A failed trace leaves the curve unknown.
    if !failed {
        met.push(Met {
            branches,
            reach,
            covered: false,
        });
    }
    found
}

fn is_apex(s: &Surface, o: &Surface, p: DVec3) -> bool {
    [s, o].iter().any(|x| match x {
        Surface::Cone(k) => k.apex().distance(p) <= tol::LINEAR,
        _ => false,
    })
}
