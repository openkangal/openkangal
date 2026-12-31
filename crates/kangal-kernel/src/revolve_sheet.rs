// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface revolution: profile paths, open or closed, turned about an axis
//! in their plane into a sheet (Surface Design's Revolve,
//! docs/design/surface-extrude-revolve.md). A child of [`crate::revolve`]:
//! the faces are those a Shaft's profile edges sweep (lines: planes, cones,
//! cylinders; arcs: spheres, tori), without the caps of a partial turn.
//!
//! A full turn of a path is closed around: the profile edges at angle 0
//! are the seams of their faces. A point of the path on the axis is a pole
//! (a cone's apex, a sphere's pole); a piece on the axis sweeps nothing.
//! Refused, besides what a Shaft refuses: a point on the axis between two
//! curves that both sweep a face (two faces would meet only at that pole).

use super::spline::spline_piece;
use super::{
    mid_and_outward, orient_loops, profile_edge, surface_of, Piece, RevolveError, Sweep, MIN_ANGLE,
};
use crate::body::{assign_shells, orient_sheet};
use crate::brep::{CoEdge, Solid};
use crate::check::check_sheet;
use crate::curve::Curve;
use crate::geom::{Frame, Plane};
use crate::profile::{arc_sweep, Path, Seg};
use crate::surface::Surface;
use crate::tol;
use glam::DVec2;
use std::f64::consts::TAU;

/// Revolves `paths` (in the frame of `plane`, made by
/// [`crate::profile::find_paths`]) about the axis through `axis_origin`
/// along `axis_dir` (plane coordinates) by `angle` radians (positive:
/// counter-clockwise about the axis direction; `2π` within `1e-9`: a full
/// turn), starting in the profile's plane. Returns the sheet and, for
/// every face in order, the index of the profile curve that swept it.
///
/// Passes [`check_sheet`]. Every path lies on one side of the axis (it may
/// touch it at its ends or along pieces lying on it).
pub fn revolve_sheet(
    plane: &Plane,
    paths: &[Path],
    axis_origin: DVec2,
    axis_dir: DVec2,
    angle: f64,
) -> Result<(Solid, Vec<usize>), RevolveError> {
    crate::diag::refused(
        module_path!(),
        "revolve_sheet",
        revolve_sheet_in(plane, paths, axis_origin, axis_dir, angle),
    )
}

/// A path in meridian coordinates.
enum Meridian {
    Chain {
        pts: Vec<DVec2>,
        pieces: Vec<Piece>,
        src: Vec<usize>,
        closed: bool,
    },
    /// A whole circle.
    Circle { c: DVec2, rho: f64, src: usize },
}

fn revolve_sheet_in(
    plane: &Plane,
    paths: &[Path],
    axis_origin: DVec2,
    axis_dir: DVec2,
    angle: f64,
) -> Result<(Solid, Vec<usize>), RevolveError> {
    if paths.is_empty() || paths.iter().any(|p| p.segs.is_empty()) {
        return Err(RevolveError::Empty);
    }
    if !angle.is_finite() || angle.abs() < MIN_ANGLE || angle.abs() > TAU + 1e-9 {
        return Err(RevolveError::BadAngle);
    }
    if !axis_origin.is_finite() || !axis_dir.is_finite() || axis_dir.length() <= tol::PARAM {
        return Err(RevolveError::BadAxis);
    }
    let d = axis_dir.normalize() * angle.signum();
    let angle = angle.abs();
    let full = angle >= TAU - 1e-9;
    let n = d.perp();
    let mut far = 0.0f64;
    for path in paths {
        for q in path.outline() {
            let w = (q - axis_origin).dot(n);
            if w.abs() > far.abs() {
                far = w;
            }
        }
    }
    let side = if far < 0.0 { -1.0 } else { 1.0 };
    let to_rh = |q: DVec2| {
        let r = side * (q - axis_origin).dot(n);
        DVec2::new(
            if r.abs() <= tol::LINEAR { 0.0 } else { r },
            (q - axis_origin).dot(d),
        )
    };
    // (r, h) is a mirror image of the plane's coordinates when side > 0:
    // arcs turn the other way.
    let mirror = side > 0.0;
    let dir3 = |v: DVec2| plane.x * v.x + plane.y * v.y;
    let z = dir3(d);
    let x = dir3(n * side);
    let sw = Sweep {
        f: Frame {
            origin: plane.point(axis_origin, 0.0),
            x,
            y: z.cross(x),
            z,
        },
        angle: if full { TAU } else { angle },
    };

    let mut meridians = Vec::with_capacity(paths.len());
    for path in paths {
        meridians.push(meridian(path, &to_rh, mirror)?);
    }
    let mut s = Solid::default();
    let mut src = Vec::new();
    for m in &meridians {
        match m {
            Meridian::Circle { c, rho, src: curve } => {
                whole_circle(&mut s, &sw, *c, *rho, *curve, full)?;
                src.push(*curve);
            }
            Meridian::Chain {
                pts,
                pieces,
                src: curves,
                closed,
            } => chain(&mut s, &mut src, &sw, pts, pieces, curves, *closed, full)?,
        }
    }
    orient_loops(&mut s);
    assign_shells(&mut s);
    orient_sheet(&mut s).map_err(|_| RevolveError::InvalidResult(Vec::new()))?;
    check_sheet(&s).map_err(RevolveError::InvalidResult)?;
    Ok((s, src))
}

/// A path in meridian coordinates `(r, h)`, refused where it crosses the
/// axis.
fn meridian(
    path: &Path,
    to_rh: &impl Fn(DVec2) -> DVec2,
    mirror: bool,
) -> Result<Meridian, RevolveError> {
    if let [Seg::Arc { center, radius, .. }] = path.segs[..] {
        if path.is_whole(0) {
            let c = to_rh(center);
            if c.x - radius < -tol::LINEAR {
                return Err(RevolveError::CrossesAxis { curve: path.src[0] });
            }
            if c.x - radius <= tol::LINEAR {
                return Err(RevolveError::SpindleTorus { curve: path.src[0] });
            }
            return Ok(Meridian::Circle {
                c,
                rho: radius,
                src: path.src[0],
            });
        }
    }
    let pts: Vec<DVec2> = path.points.iter().map(|&q| to_rh(q)).collect();
    let mut pieces = Vec::with_capacity(path.segs.len());
    for (i, seg) in path.segs.iter().enumerate() {
        let piece = match seg {
            &Seg::Arc {
                center,
                radius,
                ccw,
            } => Piece::Arc {
                c: to_rh(center),
                rho: radius,
                ccw: ccw != mirror,
            },
            Seg::Spline { curve, reversed } => spline_piece(curve, *reversed, to_rh, path.src[i])?,
            Seg::Line => Piece::Line,
        };
        // The point of an arc closest to the axis.
        if let Piece::Arc { c, rho, ccw } = piece {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (from, to) = if ccw { (a, b) } else { (b, a) };
            let low = c - DVec2::X * rho;
            let within = arc_sweep(c, from, low) < arc_sweep(c, from, to);
            if within && low.x < -tol::LINEAR {
                return Err(RevolveError::CrossesAxis { curve: path.src[i] });
            }
        }
        pieces.push(piece);
    }
    if let Some(k) = (0..pts.len()).find(|&k| pts[k].x < -tol::LINEAR) {
        let i = k.min(path.segs.len() - 1);
        return Err(RevolveError::CrossesAxis { curve: path.src[i] });
    }
    Ok(Meridian::Chain {
        pts,
        pieces,
        src: path.src.clone(),
        closed: path.closed,
    })
}

/// The face a whole circle sweeps: a torus (or a sphere when centred on
/// the axis); a full turn is closed in both directions.
fn whole_circle(
    s: &mut Solid,
    sw: &Sweep,
    c: DVec2,
    rho: f64,
    src: usize,
    full: bool,
) -> Result<(), RevolveError> {
    let piece = Piece::Arc { c, rho, ccw: true };
    let surface = surface_of(sw, c - DVec2::Y * rho, c + DVec2::X * rho, &piece, src)?
        .expect("an off-axis circle sweeps a surface");
    let top = c + DVec2::X * rho;
    let v0 = s.add_vertex(sw.point(top, 0.0));
    let v1 = if full {
        v0
    } else {
        s.add_vertex(sw.point(top, sw.angle))
    };
    let q = s.add_edge(
        Curve::Circle(sw.parallel(top)),
        [0.0, sw.angle],
        v0,
        v1,
        // The face wraps around the meridian circle: always a seam.
        true,
    );
    let e0 = s.add_edge(
        Curve::Circle(sw.meridian_circle(c, rho, 0.0)),
        [0.0, TAU],
        v0,
        v0,
        full,
    );
    let e1 = if full {
        e0
    } else {
        s.add_edge(
            Curve::Circle(sw.meridian_circle(c, rho, sw.angle)),
            [0.0, TAU],
            v1,
            v1,
            false,
        )
    };
    let lp = vec![
        CoEdge::fwd(q),
        CoEdge::fwd(e1),
        CoEdge::rev(q),
        CoEdge::rev(e0),
    ];
    // Outward: away from the circle's centre.
    let p = sw.point(top, 0.0);
    let rev = surface.normal(surface.project(p)).dot(sw.er(0.0)) < 0.0;
    s.add_face(surface, rev, vec![lp]);
    Ok(())
}

/// The faces a chain of lines and arcs sweeps, appended to `s`.
#[allow(clippy::too_many_arguments)]
fn chain(
    s: &mut Solid,
    src_out: &mut Vec<usize>,
    sw: &Sweep,
    pts: &[DVec2],
    pieces: &[Piece],
    src: &[usize],
    closed: bool,
    full: bool,
) -> Result<(), RevolveError> {
    let m = pts.len();
    let np = pieces.len();
    let next = |i: usize| (i + 1) % m;
    let on_axis = |k: usize| pts[k].x == 0.0;
    let mut surfaces: Vec<Option<Surface>> = Vec::with_capacity(np);
    for i in 0..np {
        surfaces.push(surface_of(sw, pts[i], pts[next(i)], &pieces[i], src[i])?);
    }
    // A pole between two curves that both sweep a face: the faces would
    // meet at that point only.
    for k in 0..m {
        if !on_axis(k) {
            continue;
        }
        let before = if k > 0 {
            Some(k - 1)
        } else if closed {
            Some(np - 1)
        } else {
            None
        };
        let after = (k < np).then_some(k);
        if let (Some(b), Some(a)) = (before, after) {
            if b != a && surfaces[b].is_some() && surfaces[a].is_some() {
                return Err(RevolveError::TouchesAxis { curve: src[a] });
            }
        }
    }
    let mut v0 = vec![usize::MAX; m];
    let mut v1 = vec![usize::MAX; m];
    let mut vertex = |s: &mut Solid, k: usize, end: bool| -> usize {
        if end && !full && !on_axis(k) {
            if v1[k] == usize::MAX {
                v1[k] = s.add_vertex(sw.point(pts[k], sw.angle));
            }
            v1[k]
        } else {
            if v0[k] == usize::MAX {
                v0[k] = s.add_vertex(sw.point(pts[k], 0.0));
            }
            v0[k]
        }
    };
    // Parallels of the points off the axis that a face uses.
    let used = |k: usize| {
        let before = if k > 0 {
            Some(k - 1)
        } else if closed {
            Some(np - 1)
        } else {
            None
        };
        let after = (k < np).then_some(k);
        [before, after]
            .into_iter()
            .flatten()
            .any(|i| surfaces[i].is_some())
    };
    let mut par = vec![usize::MAX; m];
    for k in 0..m {
        if !on_axis(k) && used(k) {
            let (a, b) = (vertex(s, k, false), vertex(s, k, true));
            par[k] = s.add_edge(
                Curve::Circle(sw.parallel(pts[k])),
                [0.0, sw.angle],
                a,
                b,
                // Both ends of the face of a closed spline.
                closed && np == 1,
            );
        }
    }
    let mut prof0: Vec<Option<CoEdge>> = vec![None; np];
    let mut prof1: Vec<Option<CoEdge>> = vec![None; np];
    for i in 0..np {
        let j = next(i);
        let planar = matches!(surfaces[i], Some(Surface::Plane(_)));
        if surfaces[i].is_none() || (full && planar) {
            continue;
        }
        let ends: &[bool] = if full { &[false] } else { &[false, true] };
        for &end in ends {
            let th = if end { sw.angle } else { 0.0 };
            let (va, vb) = (vertex(s, i, end), vertex(s, j, end));
            let ce = profile_edge(s, sw, pts[i], pts[j], &pieces[i], th, va, vb, full);
            if end {
                prof1[i] = Some(ce);
            } else {
                prof0[i] = Some(ce);
            }
        }
        if full {
            prof1[i] = prof0[i];
        }
    }
    for i in 0..np {
        let j = next(i);
        let Some(surface) = surfaces[i].clone() else {
            continue;
        };
        let planar = matches!(surface, Surface::Plane(_));
        let loops: Vec<Vec<CoEdge>> = if full && planar {
            let mut l: Vec<(f64, Vec<CoEdge>)> = [i, j]
                .into_iter()
                .filter(|&k| !on_axis(k))
                .map(|k| (pts[k].x, vec![CoEdge::fwd(par[k])]))
                .collect();
            l.sort_by(|a, b| b.0.total_cmp(&a.0));
            l.into_iter().map(|x| x.1).collect()
        } else {
            let (p0, p1) = (
                prof0[i].expect("a profile edge at the start"),
                prof1[i].expect("a profile edge at the end"),
            );
            let flip = CoEdge {
                edge: p0.edge,
                reversed: !p0.reversed,
            };
            let mut lp = Vec::new();
            if !on_axis(i) {
                lp.push(CoEdge::fwd(par[i]));
            }
            lp.push(p1);
            if !on_axis(j) {
                lp.push(CoEdge::rev(par[j]));
            }
            lp.push(flip);
            vec![lp]
        };
        let (mid, out2) = mid_and_outward(pts[i], pts[j], &pieces[i]);
        let p = sw.point(mid, 0.0);
        let outward = sw.er(0.0) * out2.x + sw.f.z * out2.y;
        let rev = surface.normal(surface.project(p)).dot(outward) < 0.0;
        s.add_face(surface, rev, loops);
        src_out.push(src[i]);
    }
    Ok(())
}

#[cfg(test)]
#[path = "revolve_sheet_tests.rs"]
mod tests;
