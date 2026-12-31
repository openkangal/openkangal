// SPDX-License-Identifier: AGPL-3.0-or-later
//! B-spline faces that are exactly planes, cylinders, cones, spheres or tori
//! become those surfaces on import (docs/design/step-export.md): many systems
//! write every face as a B-spline, and the analytic form measures, offsets,
//! fillets and is picked (a cylinder's axis) as the model's own.
//!
//! A candidate is guessed from the surface (the normal at the middle; a
//! straight iso-line and a circle through three points; the curvature at
//! the middle) and kept only when every point of a 9 × 9 grid over the
//! B-spline's domain lies on it within 1e-8 mm and the normals agree: an
//! exact NURBS form passes with room to spare, a fitted one does not. The
//! analytic surface's seam and poles are placed away from the face (a
//! closed cylinder's seam where the B-spline's is). The face keeps its
//! side: `reversed` turns when the analytic normal is the opposite one.
//! The solid with the new faces must pass the kernel's check; when it does
//! not, the cones and tori are left as B-splines and the check runs again
//! (a torus's seam is fixed on its outer circle and may cross a face),
//! and when that fails too the solid is kept as read.
//!
//! A cone: straight rulings whose cross-section circles change radius (the
//! axis through the centres of the first and last circle). A torus: circles
//! both ways, one family of constant radius (the tube); the axis is the
//! normal of the other family's circle.

use crate::import::taken::Many;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::surface::{Cone, Cylinder, Sphere, Surface, Torus};

/// Grid points per direction.
const N: usize = 9;
/// How far a grid point may be from the analytic surface, mm.
const TOL: f64 = 1e-8;

struct Grid {
    p: Vec<DVec3>,
    n: Vec<DVec3>,
}

impl Grid {
    fn of(b: &BsplineSurface) -> Grid {
        let [[u0, u1], [v0, v1]] = b.domain();
        let mut p = Vec::with_capacity(N * N);
        let mut n = Vec::with_capacity(N * N);
        for i in 0..N {
            for j in 0..N {
                let uv = DVec2::new(
                    u0 + (u1 - u0) * i as f64 / (N - 1) as f64,
                    v0 + (v1 - v0) * j as f64 / (N - 1) as f64,
                );
                p.push(b.eval(uv));
                n.push(b.normal(uv));
            }
        }
        Grid { p, n }
    }

    fn at(&self, i: usize, j: usize) -> DVec3 {
        self.p[i * N + j]
    }

    fn mid(&self) -> (DVec3, DVec3) {
        let k = (N / 2) * N + N / 2;
        (self.p[k], self.n[k])
    }

    /// Whether the rows `i = 0` and `i = N - 1` (dir 0) or the columns
    /// (dir 1) meet: the surface is closed that way.
    fn closed(&self, dir: usize) -> bool {
        (0..N).all(|k| {
            let (a, b) = if dir == 0 {
                (self.at(0, k), self.at(N - 1, k))
            } else {
                (self.at(k, 0), self.at(k, N - 1))
            };
            a.distance(b) <= TOL * 100.0
        })
    }
}

/// Whether every grid point lies on `s` and the normals are parallel; the
/// sign of the agreement (+1 the same side, -1 the other) and the greatest
/// distance, mm.
fn fits(s: &Surface, g: &Grid) -> Option<(f64, f64)> {
    let (mut side, mut most) = (0.0, 0.0f64);
    for (p, n) in g.p.iter().zip(&g.n) {
        let (uv, q) = s.closest(*p);
        let off = q.distance(*p);
        if off > TOL {
            return None;
        }
        most = most.max(off);
        let d = s.normal(uv).dot(*n);
        if d.abs() < 1.0 - 1e-6 {
            return None;
        }
        if side == 0.0 {
            side = d.signum();
        } else if d.signum() != side {
            return None;
        }
    }
    Some((side, most))
}

fn plane(g: &Grid) -> Option<Surface> {
    let (o, n) = g.mid();
    // A surface without a normal in its middle has none (zero).
    let n = n.try_normalize()?;
    let f = Frame::new(o, n, n.any_orthonormal_vector())?;
    Some(Surface::Plane(Plane {
        origin: o,
        x: f.x,
        y: f.y,
    }))
}

/// The circle through three points: centre and radius.
fn circle(a: DVec3, b: DVec3, c: DVec3) -> Option<(DVec3, f64)> {
    let (ab, ac) = (b - a, c - a);
    let n = ab.cross(ac);
    let nn = n.length_squared();
    if nn < 1e-24 {
        return None;
    }
    let centre =
        a + (ac.length_squared() * n.cross(ab) + ab.length_squared() * ac.cross(n)) / (2.0 * nn);
    Some((centre, centre.distance(a)))
}

/// The circle through three points: centre, radius and the unit normal of
/// its plane.
fn circle_in_plane(a: DVec3, b: DVec3, c: DVec3) -> Option<(DVec3, f64, DVec3)> {
    let (centre, r) = circle(a, b, c)?;
    let n = (b - a).cross(c - a).try_normalize()?;
    Some((centre, r, n))
}

/// A cone whose rulings run along direction `dir` of the grid.
fn cone(g: &Grid, dir: usize) -> Option<Surface> {
    let at = |c: usize, s: usize| if dir == 0 { g.at(s, c) } else { g.at(c, s) };
    let m = N / 2;
    let (c0, r0) = circle(at(0, 0), at(N / 3, 0), at(2 * N / 3, 0))?;
    let (c1, r1) = circle(at(0, N - 1), at(N / 3, N - 1), at(2 * N / 3, N - 1))?;
    let along = c1 - c0;
    let h = along.length();
    if h < 1e-9 || (r1 - r0).abs() < 1e-9 * (1.0 + r0.max(r1)) {
        return None;
    }
    let axis = along / h;
    let half_angle = ((r1 - r0) / h).atan();
    let other = 1 - dir;
    let radial = |p: DVec3| (p - c0).reject_from_normalized(axis).try_normalize();
    let x = if g.closed(other) {
        radial(at(0, m))?
    } else {
        -radial(at(m, m))?
    };
    let frame = Frame::new(c0, axis, x)?;
    Some(Surface::Cone(Cone {
        frame,
        radius: r0,
        half_angle,
    }))
}

/// A torus whose tube circles run along direction `dir` of the grid.
fn torus(g: &Grid, dir: usize) -> Option<Surface> {
    let at = |c: usize, s: usize| if dir == 0 { g.at(s, c) } else { g.at(c, s) };
    let m = N / 2;
    // The tube circle (along `dir`, through the middle) and the circle
    // around the axis (across, through the middle).
    // (Points a third apart: a closed iso-line's ends are one point.)
    let (tube, minor) = circle(at(m, 0), at(m, N / 3), at(m, 2 * N / 3))?;
    let (on_axis, _, z) = circle_in_plane(at(0, m), at(N / 3, m), at(2 * N / 3, m))?;
    let origin = on_axis + z * (tube - on_axis).dot(z);
    let major = tube.distance(origin);
    if major <= 1e-9 || minor <= 1e-9 {
        return None;
    }
    let other = 1 - dir;
    let radial = |p: DVec3| (p - origin).reject_from_normalized(z).try_normalize();
    let x = if g.closed(other) {
        radial(at(0, m))?
    } else {
        -radial(at(m, m))?
    };
    let frame = Frame::new(origin, z, x)?;
    Some(Surface::Torus(Torus {
        frame,
        major,
        minor,
    }))
}

/// A cylinder whose rulings run along direction `dir` of the grid.
fn cylinder(g: &Grid, dir: usize) -> Option<Surface> {
    let at = |c: usize, s: usize| if dir == 0 { g.at(s, c) } else { g.at(c, s) };
    let m = N / 2;
    let axis = (at(m, N - 1) - at(m, 0)).try_normalize()?;
    let (centre, r) = circle(at(0, m), at(N / 3, m), at(2 * N / 3, m))?;
    // The radial direction where the seam goes: the B-spline's own seam
    // when it closes around, else opposite the middle of the face.
    let other = 1 - dir;
    let radial = |p: DVec3| (p - centre).reject_from_normalized(axis).try_normalize();
    let x = if g.closed(other) {
        radial(at(0, m))?
    } else {
        -radial(at(m, m))?
    };
    let frame = Frame::new(centre, axis, x)?;
    Some(Surface::Cylinder(Cylinder { frame, radius: r }))
}

fn sphere(b: &BsplineSurface, g: &Grid) -> Option<Surface> {
    if g.closed(0) || g.closed(1) {
        return None;
    }
    let [[u0, u1], [v0, v1]] = b.domain();
    let (k1, k2) = b.curvatures(DVec2::new(0.5 * (u0 + u1), 0.5 * (v0 + v1)))?;
    if k1.abs() < 1e-12 || (k1 - k2).abs() > 1e-6 * k1.abs() {
        return None;
    }
    let r = 1.0 / k1.abs();
    let (p, n) = g.mid();
    let centre = [p - n * r, p + n * r]
        .into_iter()
        .find(|c| g.p.iter().all(|q| (q.distance(*c) - r).abs() <= TOL))?;
    let m = (p - centre).try_normalize()?;
    let z = m.any_orthonormal_vector();
    // The poles a quarter turn from the middle; no grid point near one.
    if g.p.iter().any(|q| ((*q - centre) / r).dot(z).abs() > 0.98) {
        return None;
    }
    let frame = Frame::new(centre, z, -m)?;
    Some(Surface::Sphere(Sphere { frame, radius: r }))
}

/// The analytic surface `b` is exactly, and whether the face must turn to
/// keep its side, and how far apart they are; cones and tori only when `curved`
/// is set.
fn recognise(b: &BsplineSurface, curved: bool) -> Option<(Surface, bool, f64)> {
    let g = Grid::of(b);
    let mut candidates = Vec::new();
    candidates.extend(plane(&g));
    candidates.extend(cylinder(&g, 0));
    candidates.extend(cylinder(&g, 1));
    candidates.extend(sphere(b, &g));
    if curved {
        candidates.extend(cone(&g, 0));
        candidates.extend(cone(&g, 1));
        candidates.extend(torus(&g, 0));
        candidates.extend(torus(&g, 1));
    }
    candidates
        .into_iter()
        .find_map(|s| fits(&s, &g).map(|(side, off)| (s, side < 0.0, off)))
}

/// `solid` with its B-spline faces that are exactly planes, cylinders,
/// cones, spheres or tori made so; the faces changed. The solid
/// is left as it was when the result would not pass the kernel's check
/// (first without the cones and tori).
pub fn recognise_faces(solid: &mut Solid) -> Many {
    for curved in [true, false] {
        if let Some((next, changed)) = recognised(solid, curved) {
            *solid = next;
            return changed;
        }
    }
    Many::default()
}

/// The solid with its faces recognised, when any changed and the result
/// passes the check.
fn recognised(solid: &Solid, curved: bool) -> Option<(Solid, Many)> {
    let mut next = solid.clone();
    let mut changed = Many::default();
    for f in &mut next.faces {
        let Surface::Bspline(b) = &f.surface else {
            continue;
        };
        if let Some((s, turn, off)) = recognise(b, curved) {
            f.surface = s;
            if turn {
                f.reversed = !f.reversed;
            }
            changed.add(off);
        }
    }
    if changed.count == 0 {
        return None;
    }
    use kangal_kernel::brep::BodyKind;
    let ok = match next.kind() {
        Some(BodyKind::Solid) => kangal_kernel::check::check_solid(&next).is_ok(),
        Some(BodyKind::Sheet) => kangal_kernel::check::check_sheet(&next).is_ok(),
        _ => false,
    };
    ok.then_some((next, changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_without_a_normal_is_no_plane() {
        let flat = |n: DVec3| Grid {
            p: vec![DVec3::ONE; N * N],
            n: vec![n; N * N],
        };
        assert!(plane(&flat(DVec3::ZERO)).is_none());
        assert!(plane(&flat(DVec3::Y)).is_some());
    }
}
