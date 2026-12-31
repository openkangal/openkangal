// SPDX-License-Identifier: AGPL-3.0-or-later
//! Revolution: a planar profile turned about an axis lying in its plane. The
//! kernel operation behind Shaft and Groove (docs/design/revolve.md).
//!
//! The profile is mapped to meridian coordinates `(r, h)`: distance from the
//! axis and height along it. Every profile segment sweeps one face:
//!
//! | Segment | Surface |
//! |---------|---------|
//! | line ⟂ axis | plane (disc, annulus, or their sectors) |
//! | line ∥ axis | cylinder (none when it lies on the axis) |
//! | oblique line | cone (apex where it reaches the axis) |
//! | arc / circle centred on the axis | sphere |
//! | arc / circle off the axis | ring torus |
//! | arc whose circle reaches the axis | rational B-spline, exact ([`spline`]) |
//! | spline | rational B-spline, exact ([`spline`]) |
//!
//! Profile corners off the axis sweep parallels (circles or arcs); corners on
//! the axis are poles / apexes (vertices). A full turn has seams (the profile
//! edges at angle 0); a partial turn has two planar caps. A full turn of a
//! profile that meets the axis along separate stretches closes several
//! shells: one inside another is its void (a hollow ball), one beside
//! another a lump of its own. Faces are oriented
//! from the profile (the material is on the left of every profile loop in
//! `(r, h)`), and their loops are turned to match in the parameter plane.

use crate::brep::{CoEdge, Solid};
use crate::bspline::BsplineCurve2;
use crate::check::{check_solid, Defect};
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::prism::FaceTag;
use crate::profile::{arc_sweep, LoopKind, Region, Seg};
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

#[path = "revolve_sheet.rs"]
mod sheet;
pub use sheet::revolve_sheet;
#[path = "revolve_spline.rs"]
mod spline;

/// Why a profile cannot be revolved.
#[derive(Clone, Debug, PartialEq)]
pub enum RevolveError {
    /// No regions.
    Empty,
    /// The angle is not finite, too small, or larger than a full turn.
    BadAngle,
    /// The axis direction is zero or not finite.
    BadAxis,
    /// Profile curve `curve` crosses the axis (the profile must lie on one
    /// side; touching the axis at points or along segments is fine).
    CrossesAxis { curve: usize },
    /// A surface revolution's path touches the axis at the start of curve
    /// `curve`, between two curves that both sweep a face: the faces would
    /// meet at that point only (a sheet refuses it; a path may end on the
    /// axis).
    TouchesAxis { curve: usize },
    /// The arc or circle `curve` touches the axis without ending there (or
    /// ends there running along it): what it sweeps would be pinched to a
    /// point. An arc that ends on the axis at an angle is fine.
    SpindleTorus { curve: usize },
    /// The result failed the checker (a bug; never returned as a solid).
    InvalidResult(Vec<Defect>),
}

impl std::fmt::Display for RevolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RevolveError::Empty => write!(f, "nothing to revolve"),
            RevolveError::BadAngle => write!(f, "the angle must be in (0, 360°]"),
            RevolveError::BadAxis => write!(f, "the axis has no direction"),
            RevolveError::CrossesAxis { curve } => {
                write!(f, "profile curve {curve} crosses the axis")
            }
            RevolveError::TouchesAxis { curve } => write!(
                f,
                "the profile touches the axis where curve {curve} starts, between two curves"
            ),
            RevolveError::SpindleTorus { curve } => write!(
                f,
                "profile arc {curve} touches the axis without crossing it: the body would be pinched to a point there"
            ),
            RevolveError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for RevolveError {}

/// Smallest angle of a partial revolution (radians).
const MIN_ANGLE: f64 = 1e-6;

/// A profile segment in meridian coordinates.
#[derive(Clone, Debug)]
enum Piece {
    Line,
    /// An arc around `c` of radius `rho`, counter-clockwise in `(r, h)` when
    /// `ccw`.
    Arc {
        c: DVec2,
        rho: f64,
        ccw: bool,
    },
    /// A spline in `(r, h)`, run the way of the profile.
    Spline(Arc<BsplineCurve2>),
}

/// A profile loop in meridian coordinates, material on its left.
#[derive(Clone, Debug)]
enum Ring {
    Chain {
        pts: Vec<DVec2>,
        pieces: Vec<Piece>,
        src: Vec<usize>,
    },
    Circle {
        c: DVec2,
        rho: f64,
        src: usize,
        /// A hole of its region (the material is outside the circle).
        hole: bool,
    },
}

fn flip(c: CoEdge) -> CoEdge {
    CoEdge {
        edge: c.edge,
        reversed: !c.reversed,
    }
}

fn reversed(lp: &[CoEdge]) -> Vec<CoEdge> {
    lp.iter().rev().map(|&c| flip(c)).collect()
}

/// The meridian geometry: the axis frame (`z` along the axis, `x` towards
/// the profile) and the angle.
struct Sweep {
    f: Frame,
    angle: f64,
}

impl Sweep {
    fn er(&self, th: f64) -> DVec3 {
        self.f.x * th.cos() + self.f.y * th.sin()
    }

    fn point(&self, q: DVec2, th: f64) -> DVec3 {
        self.f.origin + self.er(th) * q.x + self.f.z * q.y
    }

    /// The parallel through meridian point `q`: circle about the axis,
    /// parameter = angle.
    fn parallel(&self, q: DVec2) -> Circle {
        Circle {
            center: self.f.origin + self.f.z * q.y,
            x: self.f.x,
            y: self.f.y,
            radius: q.x,
        }
    }

    /// The circle of the meridian plane at angle `th` around `c`: parameter
    /// = angle in `(r, h)`.
    fn meridian_circle(&self, c: DVec2, rho: f64, th: f64) -> Circle {
        Circle {
            center: self.point(c, th),
            x: self.er(th),
            y: self.f.z,
            radius: rho,
        }
    }

    /// The frame on the axis at height `h` (surfaces' `u` = angle).
    fn frame_at(&self, h: f64) -> Frame {
        Frame {
            origin: self.f.origin + self.f.z * h,
            ..self.f
        }
    }
}

/// The surface swept by the piece from `a` to `b`; `None` for a segment on
/// the axis.
fn surface_of(
    sw: &Sweep,
    a: DVec2,
    b: DVec2,
    piece: &Piece,
    src: usize,
) -> Result<Option<Surface>, RevolveError> {
    match piece {
        Piece::Line => {
            let d = b - a;
            let len = d.length();
            if d.y.abs() <= tol::PARAM * len {
                return Ok(Some(Surface::Plane(Plane {
                    origin: sw.f.origin + sw.f.z * a.y,
                    x: sw.f.x,
                    y: sw.f.y,
                })));
            }
            if d.x.abs() <= tol::PARAM * len {
                if a.x <= tol::LINEAR {
                    return Ok(None);
                }
                return Ok(Some(Surface::Cylinder(Cylinder {
                    frame: sw.frame_at(0.0),
                    radius: a.x,
                })));
            }
            // Radius a.x at v = 0 (the frame at a's height), growing by
            // d.x / d.y per unit of height.
            Ok(Some(Surface::Cone(Cone {
                frame: sw.frame_at(a.y),
                radius: a.x,
                half_angle: (d.x / d.y).atan(),
            })))
        }
        &Piece::Arc { c, rho, ccw } => {
            if c.x.abs() <= tol::LINEAR {
                Ok(Some(Surface::Sphere(Sphere {
                    frame: sw.frame_at(c.y),
                    radius: rho,
                })))
            } else if c.x - rho > tol::LINEAR {
                Ok(Some(Surface::Torus(Torus {
                    frame: sw.frame_at(c.y),
                    major: c.x,
                    minor: rho,
                })))
            } else {
                let pinched = RevolveError::SpindleTorus { curve: src };
                let arc = spline::arc_piece([a, b], c, rho, ccw).ok_or(pinched)?;
                spline::surface(sw, &arc)
                    .map(Some)
                    .map_err(|_| RevolveError::InvalidResult(Vec::new()))
            }
        }
        Piece::Spline(c) => spline::surface(sw, c)
            .map(Some)
            .map_err(|_| RevolveError::InvalidResult(Vec::new())),
    }
}

/// The middle of a piece and the outward direction there (right of the
/// direction of travel), in `(r, h)`.
fn mid_and_outward(a: DVec2, b: DVec2, piece: &Piece) -> (DVec2, DVec2) {
    match piece {
        Piece::Line => {
            let t = b - a;
            ((a + b) / 2.0, DVec2::new(t.y, -t.x))
        }
        &Piece::Arc { c, ccw, .. } => {
            let (from, to) = if ccw { (a, b) } else { (b, a) };
            let m = crate::profile::arc_mid(c, from, to);
            let radial = m - c;
            // Counter-clockwise the material is inside the circle.
            (m, if ccw { radial } else { -radial })
        }
        Piece::Spline(c) => {
            let [a, b] = c.domain();
            let t = c.d1((a + b) / 2.0);
            (c.eval((a + b) / 2.0), DVec2::new(t.y, -t.x))
        }
    }
}

/// Revolves `regions` (in the frame of `plane`, as made by
/// [`crate::profile::regions`]) about the axis through `axis_origin` along
/// `axis_dir` (both in the plane's coordinates) by `angle` radians
/// (positive: counter-clockwise about the axis direction; `2π` or more within
/// `1e-9`: a full turn). Returns, for every face of the solid in order, what
/// made it (`Side { curve }` with the profile curve's index, `StartCap` at
/// angle 0 = the profile's plane, `EndCap` at `angle`).
///
/// Every region becomes one lump. With a full turn a hole of the profile
/// becomes a void (a ring-shaped cavity); with a partial turn it cuts through
/// the caps.
pub fn revolve(
    plane: &Plane,
    regions: &[Region],
    axis_origin: DVec2,
    axis_dir: DVec2,
    angle: f64,
) -> Result<(Solid, Vec<FaceTag>), RevolveError> {
    crate::diag::refused(
        module_path!(),
        "revolve",
        revolve_in(plane, regions, axis_origin, axis_dir, angle),
    )
}

/// [`revolve`] without the log line of a refusal.
fn revolve_in(
    plane: &Plane,
    regions: &[Region],
    axis_origin: DVec2,
    axis_dir: DVec2,
    angle: f64,
) -> Result<(Solid, Vec<FaceTag>), RevolveError> {
    if regions.is_empty() {
        return Err(RevolveError::Empty);
    }
    if !angle.is_finite() || angle.abs() < MIN_ANGLE || angle.abs() > TAU + 1e-9 {
        return Err(RevolveError::BadAngle);
    }
    if !axis_origin.is_finite() || !axis_dir.is_finite() || axis_dir.length() <= tol::PARAM {
        return Err(RevolveError::BadAxis);
    }
    // A negative angle turns the other way: about the reversed axis.
    let d = axis_dir.normalize() * angle.signum();
    let angle = angle.abs();
    let full = angle >= TAU - 1e-9;
    let n = d.perp();
    // The side of the axis the profile is on.
    let mut far = 0.0f64;
    for region in regions {
        for lp in std::iter::once(&region.outer).chain(&region.holes) {
            for q in lp.outline() {
                let w = (q - axis_origin).dot(n);
                if w.abs() > far.abs() {
                    far = w;
                }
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
    // (r, h) = [side·n; d]·q has determinant −side: a mirror when side > 0.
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

    // The profile in meridian coordinates, material on the left.
    let mut all: Vec<Vec<Ring>> = Vec::new();
    for region in regions {
        let mut rings = Vec::new();
        for lp_ref in std::iter::once(&region.outer).chain(&region.holes) {
            let lp = if mirror {
                lp_ref.reversed()
            } else {
                lp_ref.clone()
            };
            let ring = match lp.kind {
                LoopKind::Circle { center, radius } => {
                    let c = to_rh(center);
                    if c.x - radius < -tol::LINEAR {
                        return Err(RevolveError::CrossesAxis { curve: lp.src[0] });
                    }
                    if c.x - radius <= tol::LINEAR {
                        return Err(RevolveError::SpindleTorus { curve: lp.src[0] });
                    }
                    Ring::Circle {
                        c,
                        rho: radius,
                        src: lp.src[0],
                        hole: !std::ptr::eq(lp_ref, &region.outer),
                    }
                }
                LoopKind::Chain => {
                    let pts: Vec<DVec2> = lp.points.iter().map(|&q| to_rh(q)).collect();
                    let mut pieces = Vec::new();
                    for (i, seg) in lp.segs.iter().enumerate() {
                        pieces.push(match seg {
                            Seg::Line => Piece::Line,
                            &Seg::Arc {
                                center,
                                radius,
                                ccw,
                            } => Piece::Arc {
                                c: to_rh(center),
                                rho: radius,
                                ccw: if mirror { !ccw } else { ccw },
                            },
                            Seg::Spline { curve, reversed } => {
                                spline::spline_piece(curve, *reversed, &to_rh, lp.src[i])?
                            }
                        });
                        // The closest point of an arc to the axis.
                        if let Piece::Arc { c, rho, ccw } = pieces[i] {
                            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                            let (from, to) = if ccw { (a, b) } else { (b, a) };
                            let low = c - DVec2::X * rho;
                            let within = arc_sweep(c, from, low) < arc_sweep(c, from, to);
                            if within && low.x < -tol::LINEAR {
                                return Err(RevolveError::CrossesAxis { curve: lp.src[i] });
                            }
                        }
                    }
                    if let Some(i) = (0..pts.len()).find(|&i| pts[i].x < -tol::LINEAR) {
                        return Err(RevolveError::CrossesAxis { curve: lp.src[i] });
                    }
                    Ring::Chain {
                        pts,
                        pieces,
                        src: lp.src.clone(),
                    }
                }
            };
            rings.push(ring);
        }
        all.push(rings);
    }

    let mut s = Solid::default();
    let mut tags: Vec<FaceTag> = Vec::new();
    // Faces per region: (outer ring faces, faces per hole ring, cap faces).
    let mut groups: Vec<(Vec<usize>, Vec<Vec<usize>>)> = Vec::new();
    for (rings, region) in all.iter().zip(regions) {
        let mut ring_faces: Vec<Vec<usize>> = Vec::new();
        let mut cap0: Vec<Vec<CoEdge>> = Vec::new();
        let mut cap1: Vec<Vec<CoEdge>> = Vec::new();
        for ring in rings {
            let mut faces = Vec::new();
            match ring {
                Ring::Circle { c, rho, src, .. } => {
                    let surface = surface_of(
                        &sw,
                        *c - DVec2::Y * *rho,
                        *c + DVec2::X * *rho,
                        &Piece::Arc {
                            c: *c,
                            rho: *rho,
                            ccw: true,
                        },
                        *src,
                    )?
                    .expect("an off-axis circle sweeps a surface");
                    let top = *c + DVec2::X * *rho;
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
                        true,
                    );
                    let e0 = s.add_edge(
                        Curve::Circle(sw.meridian_circle(*c, *rho, 0.0)),
                        [0.0, TAU],
                        v0,
                        v0,
                        full,
                    );
                    let e1 = if full {
                        e0
                    } else {
                        s.add_edge(
                            Curve::Circle(sw.meridian_circle(*c, *rho, sw.angle)),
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
                    // Counter-clockwise ring (outer): material inside the
                    // tube, outward away from its centre circle.
                    let ccw = ring_is_ccw(ring);
                    let p = sw.point(top, 0.0);
                    let out = sw.er(0.0);
                    let outward = if ccw { out } else { -out };
                    let rev = surface.normal(surface.project(p)).dot(outward) < 0.0;
                    faces.push(s.add_face(surface, rev, vec![lp]));
                    tags.push(FaceTag::Side { curve: *src });
                    cap0.push(vec![CoEdge::fwd(e0)]);
                    cap1.push(vec![CoEdge::fwd(e1)]);
                }
                Ring::Chain { pts, pieces, src } => {
                    let m = pts.len();
                    let on_axis = |k: usize| pts[k].x == 0.0;
                    // Vertices at angle 0 and at the end (one on the axis).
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
                    // Parallels of the corners off the axis.
                    let mut par = vec![usize::MAX; m];
                    for k in 0..m {
                        if !on_axis(k) {
                            let (a, b) = (vertex(&mut s, k, false), vertex(&mut s, k, true));
                            par[k] = s.add_edge(
                                Curve::Circle(sw.parallel(pts[k])),
                                [0.0, sw.angle],
                                a,
                                b,
                                // Both ends of the face of a closed spline.
                                m == 1,
                            );
                        }
                    }
                    // Surfaces, and profile edges at angle 0 and at the end.
                    let mut surfaces = Vec::with_capacity(m);
                    for i in 0..m {
                        let j = (i + 1) % m;
                        surfaces.push(surface_of(&sw, pts[i], pts[j], &pieces[i], src[i])?);
                    }
                    let mut prof0: Vec<Option<CoEdge>> = vec![None; m];
                    let mut prof1: Vec<Option<CoEdge>> = vec![None; m];
                    for i in 0..m {
                        let j = (i + 1) % m;
                        let planar = matches!(surfaces[i], Some(Surface::Plane(_)));
                        let axis_seg = surfaces[i].is_none();
                        if full && (planar || axis_seg) {
                            continue;
                        }
                        let ends: &[bool] = if full || axis_seg {
                            &[false]
                        } else {
                            &[false, true]
                        };
                        for &end in ends {
                            let th = if end { sw.angle } else { 0.0 };
                            let (va, vb) = (vertex(&mut s, i, end), vertex(&mut s, j, end));
                            let ce = profile_edge(
                                &mut s, &sw, pts[i], pts[j], &pieces[i], th, va, vb, full,
                            );
                            if end {
                                prof1[i] = Some(ce);
                            } else {
                                prof0[i] = Some(ce);
                            }
                        }
                        if !end_needed(full, axis_seg) {
                            prof1[i] = prof0[i];
                        }
                    }
                    // Side faces.
                    for i in 0..m {
                        let j = (i + 1) % m;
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
                            // The outer circle first.
                            l.sort_by(|a, b| b.0.total_cmp(&a.0));
                            l.into_iter().map(|x| x.1).collect()
                        } else {
                            let (p0, p1) = (prof0[i].unwrap(), prof1[i].unwrap());
                            let mut lp = Vec::new();
                            if !on_axis(i) {
                                lp.push(CoEdge::fwd(par[i]));
                            }
                            lp.push(p1);
                            if !on_axis(j) {
                                lp.push(CoEdge::rev(par[j]));
                            }
                            lp.push(flip(p0));
                            vec![lp]
                        };
                        let (mid, out2) = mid_and_outward(pts[i], pts[j], &pieces[i]);
                        let p = sw.point(mid, 0.0);
                        let outward = sw.er(0.0) * out2.x + sw.f.z * out2.y;
                        let rev = surface.normal(surface.project(p)).dot(outward) < 0.0;
                        faces.push(s.add_face(surface, rev, loops));
                        tags.push(FaceTag::Side { curve: src[i] });
                    }
                    if !full {
                        cap0.push(prof0.iter().map(|c| c.unwrap()).collect());
                        cap1.push(prof1.iter().map(|c| c.unwrap()).collect());
                    }
                }
            }
            ring_faces.push(faces);
        }
        let mut caps = Vec::new();
        if !full {
            let start = Plane {
                origin: sw.f.origin,
                x: sw.f.x,
                y: sw.f.z,
            };
            let end = Plane {
                origin: sw.f.origin,
                x: sw.f.z,
                y: sw.er(sw.angle),
            };
            caps.push(s.add_face(Surface::Plane(start), false, cap0));
            tags.push(FaceTag::StartCap {
                outer: region.outer.src.clone(),
            });
            caps.push(s.add_face(Surface::Plane(end), false, cap1));
            tags.push(FaceTag::EndCap {
                outer: region.outer.src.clone(),
            });
        }
        let mut outer = ring_faces.remove(0);
        if !full {
            outer.extend(ring_faces.drain(..).flatten());
            outer.extend(caps);
            groups.push((outer, ring_faces));
        } else {
            // A full turn of an outer loop that meets the axis along
            // separate stretches closes several shells (the section of a
            // hollow ball, two blocks on one axis): one inside another is
            // a void of it, one beside another a solid of its own.
            let mut shells = connected(&s, outer);
            shells.sort_by(|a, b| extent(&s, b).1.total_cmp(&extent(&s, a).1));
            let mut own: Vec<(Vec<usize>, Vec<Vec<usize>>)> = Vec::new();
            for shell in shells {
                let (bx, _) = extent(&s, &shell);
                match own
                    .iter_mut()
                    .find(|(o, _)| contains(&extent(&s, o).0, &bx))
                {
                    Some((_, voids)) => voids.push(shell),
                    None => own.push((shell, Vec::new())),
                }
            }
            // The holes of the profile: voids of the solid around them.
            for ring in ring_faces {
                let (bx, _) = extent(&s, &ring);
                let k = own
                    .iter()
                    .position(|(o, _)| contains(&extent(&s, o).0, &bx))
                    .unwrap_or(0);
                own[k].1.push(ring);
            }
            groups.extend(own);
        }
    }

    orient_loops(&mut s);
    for (outer, voids) in groups {
        let lump = s.add_lump(outer);
        for v in voids {
            s.add_void(lump, v);
        }
    }
    check_solid(&s).map_err(RevolveError::InvalidResult)?;
    Ok((s, tags))
}

/// `faces` split into the sets that share edges with each other.
fn connected(s: &Solid, faces: Vec<usize>) -> Vec<Vec<usize>> {
    let edges =
        |f: usize| -> Vec<usize> { s.faces[f].loops.iter().flatten().map(|c| c.edge).collect() };
    let mut left = faces;
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut set = vec![first];
        let mut reach = edges(first);
        loop {
            let (joined, rest): (Vec<usize>, Vec<usize>) = left
                .iter()
                .partition(|&&f| edges(f).iter().any(|e| reach.contains(e)));
            if joined.is_empty() {
                break;
            }
            for &f in &joined {
                reach.extend(edges(f));
            }
            set.extend(joined);
            left = rest;
        }
        out.push(set);
    }
    out
}

/// The box round the edges of `faces` (sampled) and its diagonal.
fn extent(s: &Solid, faces: &[usize]) -> ([DVec3; 2], f64) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for c in faces
        .iter()
        .flat_map(|&f| s.faces[f].loops.iter().flatten())
    {
        let e = &s.edges[c.edge];
        for i in 0..=8 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / 8.0);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    ([lo, hi], (hi - lo).length())
}

/// Is the box `inner` inside `outer` (and not the same)?
fn contains(outer: &[DVec3; 2], inner: &[DVec3; 2]) -> bool {
    let t = tol::LINEAR;
    let inside =
        (inner[0] - outer[0]).min_element() >= -t && (outer[1] - inner[1]).min_element() >= -t;
    inside && outer != inner
}

fn end_needed(full: bool, axis_seg: bool) -> bool {
    !(full || axis_seg)
}

fn ring_is_ccw(ring: &Ring) -> bool {
    match ring {
        Ring::Circle { hole, .. } => !hole,
        Ring::Chain { pts, .. } => crate::profile::area(pts) > 0.0,
    }
}

/// The co-edge of the profile piece from `a` to `b` in the meridian plane at
/// angle `th`, between vertices `va` and `vb`.
#[allow(clippy::too_many_arguments)]
fn profile_edge(
    s: &mut Solid,
    sw: &Sweep,
    a: DVec2,
    b: DVec2,
    piece: &Piece,
    th: f64,
    va: usize,
    vb: usize,
    seam: bool,
) -> CoEdge {
    match piece {
        Piece::Line => {
            let (pa, pb) = (s.vertices[va], s.vertices[vb]);
            CoEdge::fwd(s.add_edge(
                Curve::Line(Line::through(pa, pb)),
                [0.0, pa.distance(pb)],
                va,
                vb,
                seam,
            ))
        }
        &Piece::Arc { c, rho, ccw } => {
            let circle = sw.meridian_circle(c, rho, th);
            let (from, to, vf, vt) = if ccw { (a, b, va, vb) } else { (b, a, vb, va) };
            let t0 = (from - c).y.atan2((from - c).x);
            let t1 = t0 + arc_sweep(c, from, to);
            let e = s.add_edge(Curve::Circle(circle), [t0, t1], vf, vt, seam);
            if ccw {
                CoEdge::fwd(e)
            } else {
                CoEdge::rev(e)
            }
        }
        Piece::Spline(c) => {
            let curve = spline::lifted(sw, c, th);
            let ends = curve.domain();
            CoEdge::fwd(s.add_edge(Curve::Bspline(Arc::new(curve)), ends, va, vb, seam))
        }
    }
}

/// Turns every loop so the material is on its left: outer loops
/// counter-clockwise relative to the outward normal, holes clockwise (in the
/// plane for planar faces, in the parameter plane for curved ones).
fn orient_loops(s: &mut Solid) {
    let samples = crate::uv::edge_samples(s, 32);
    for f in 0..s.faces.len() {
        let face = s.faces[f].clone();
        let mut loops = face.loops.clone();
        for (k, lp) in loops.iter_mut().enumerate() {
            let area = match face.plane() {
                Some(pl) => {
                    let pts: Vec<DVec2> = crate::uv::loop_points(lp, &samples)
                        .into_iter()
                        .map(|p| pl.project(p))
                        .collect();
                    crate::profile::area(&pts)
                }
                None => match crate::uv::loop_uv(&face, lp, &samples) {
                    Ok(uv) => {
                        let a = crate::uv::signed_area(&uv);
                        if face.reversed {
                            -a
                        } else {
                            a
                        }
                    }
                    Err(_) => continue,
                },
            };
            if (area > 0.0) != (k == 0) {
                *lp = reversed(lp);
            }
        }
        s.faces[f].loops = loops;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{boolean, Operation};
    use crate::check::check_solid_deep;
    use crate::primitive::{make_box, make_cylinder};
    use crate::profile::{find_loops, regions, Curve2};
    use crate::tess::tessellate_with;
    use std::f64::consts::{FRAC_PI_2, PI};

    /// The plane z = 0 with the axis along its y axis: profile x = r, y = h.
    fn xy() -> Plane {
        Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        }
    }

    fn line(a: (f64, f64), b: (f64, f64)) -> Curve2 {
        Curve2::Line {
            a: DVec2::new(a.0, a.1),
            b: DVec2::new(b.0, b.1),
        }
    }

    fn poly(p: &[(f64, f64)]) -> Vec<Curve2> {
        (0..p.len())
            .map(|i| line(p[i], p[(i + 1) % p.len()]))
            .collect()
    }

    fn rect(r0: f64, h0: f64, r1: f64, h1: f64) -> Vec<Curve2> {
        poly(&[(r0, h0), (r1, h0), (r1, h1), (r0, h1)])
    }

    fn regs(curves: &[Curve2]) -> Vec<Region> {
        regions(&find_loops(curves, 1e-9))
    }

    fn rev(curves: &[Curve2], angle: f64) -> Result<(Solid, Vec<FaceTag>), RevolveError> {
        revolve(&xy(), &regs(curves), DVec2::ZERO, DVec2::Y, angle)
    }

    const ANGLES: [f64; 6] = [TAU, FRAC_PI_2, PI, 1.5 * PI, 1e-3, TAU - 1e-3];

    /// Revolves at every angle and checks the volume against `moment · angle`
    /// (Pappus: the area's first moment about the axis times the angle).
    fn pappus(name: &str, curves: &[Curve2], moment: f64, deep: bool) {
        for angle in ANGLES {
            let (s, tags) = rev(curves, angle).unwrap_or_else(|e| panic!("{name} {angle}: {e}"));
            assert_eq!(tags.len(), s.faces.len());
            let caps = tags
                .iter()
                .filter(|t| !matches!(t, FaceTag::Side { .. }))
                .count();
            assert_eq!(caps, if angle >= TAU { 0 } else { 2 }, "{name} {angle}");
            let v = tessellate_with(&s, 256).volume();
            let e = moment * angle;
            assert!(
                (v - e).abs() <= 2e-3 * e.abs() + 1e-12,
                "{name} at {angle}: volume {v}, expected {e}"
            );
            if deep && (angle == TAU || angle == PI) {
                check_solid_deep(&s).unwrap_or_else(|d| panic!("{name} {angle}: {d:?}"));
            }
        }
    }

    /// A profile that meets the axis along two stretches (a C open to the
    /// axis): a full turn is a solid with a closed cavity, its outer shell
    /// and a void; a part turn one shell through the caps.
    #[test]
    fn a_profile_meeting_the_axis_twice_makes_a_cavity() {
        let c = poly(&[
            (0.0, 0.0),
            (3.0, 0.0),
            (3.0, 4.0),
            (0.0, 4.0),
            (0.0, 3.0),
            (2.0, 3.0),
            (2.0, 1.0),
            (0.0, 1.0),
        ]);
        // Moment: 3²/2 · 4 − 2²/2 · 2.
        pappus("cavity", &c, 14.0, true);
        let (s, _) = rev(&c, TAU).unwrap();
        assert_eq!(s.lumps.len(), 1);
        assert_eq!(s.lumps[0].shells.len(), 2);
    }

    #[test]
    fn rectangles_triangles_and_arcs() {
        // Tube: rectangle r ∈ [1, 3], h ∈ [0, 2]: moment = ∫ r dA = 8.
        pappus("tube", &rect(1.0, 0.0, 3.0, 2.0), 8.0, true);
        // Cylinder: the rectangle touches the axis along a side.
        pappus("cylinder", &rect(0.0, 0.0, 2.0, 3.0), 6.0, true);
        // Cone: right triangle on the axis.
        pappus(
            "cone",
            &poly(&[(0.0, 0.0), (2.0, 0.0), (0.0, 3.0)]),
            2.0,
            true,
        );
        // Truncated cone with a hole through it (an oblique tube).
        pappus(
            "oblique",
            &poly(&[(1.0, 0.0), (3.0, 0.0), (2.0, 2.0), (1.0, 2.0)]),
            // ∫ r dA over the trapezoid: rectangle [1,2]x[0,2] (3) plus the
            // triangle (2,0),(3,0),(2,2) (area 1, r̄ = 7/3).
            3.0 + 7.0 / 3.0,
            true,
        );
        // Sphere: a half disc on the axis.
        let half = vec![
            Curve2::Arc {
                center: DVec2::ZERO,
                start: DVec2::new(0.0, -2.0),
                end: DVec2::new(0.0, 2.0),
            },
            line((0.0, 2.0), (0.0, -2.0)),
        ];
        // ∫ r dA = (area 2π)·(4·2 / 3π).
        pappus("sphere", &half, 16.0 / 3.0, true);
        // Torus: a circle off the axis (area π, r̄ = 3).
        let circle = vec![Curve2::Circle {
            center: DVec2::new(3.0, 1.0),
            radius: 1.0,
        }];
        pappus("torus", &circle, 3.0 * PI, true);
        // A rectangle with a bulge (half circle) on top: 8 + (π/2)·2.
        let bulge = vec![
            line((1.0, 2.0), (1.0, 0.0)),
            line((1.0, 0.0), (3.0, 0.0)),
            line((3.0, 0.0), (3.0, 2.0)),
            Curve2::Arc {
                center: DVec2::new(2.0, 2.0),
                start: DVec2::new(3.0, 2.0),
                end: DVec2::new(1.0, 2.0),
            },
        ];
        pappus("bulge", &bulge, 8.0 + PI, true);
        // A rectangle with a circular hole: 64 − 4π.
        let mut holed = rect(2.0, 0.0, 6.0, 4.0);
        holed.push(Curve2::Circle {
            center: DVec2::new(4.0, 2.0),
            radius: 1.0,
        });
        pappus("holed", &holed, 64.0 - 4.0 * PI, false);
        // A cone on the axis with a dome (sphere arc meeting the axis).
        let dome = vec![
            line((0.0, 0.0), (2.0, 0.0)),
            Curve2::Arc {
                center: DVec2::ZERO,
                start: DVec2::new(2.0, 0.0),
                end: DVec2::new(0.0, 2.0),
            },
            line((0.0, 2.0), (0.0, 0.0)),
        ];
        // Quarter disc of radius 2: ∫ r dA = 8 / 3.
        pappus("dome", &dome, 8.0 / 3.0, true);
    }

    #[test]
    fn topology_of_full_and_partial_turns() {
        let (s, _) = rev(&rect(1.0, 0.0, 3.0, 2.0), TAU).unwrap();
        // A ring: 4 faces (2 planes, 2 cylinders), genus 1.
        assert_eq!(s.faces.len(), 4);
        assert_eq!(s.shell_euler(0), 0);
        let (s, tags) = rev(&rect(1.0, 0.0, 3.0, 2.0), FRAC_PI_2).unwrap();
        assert_eq!(s.faces.len(), 6);
        assert_eq!(s.shell_euler(0), 2);
        assert_eq!(
            tags.iter()
                .filter(|t| matches!(t, FaceTag::Side { .. }))
                .count(),
            4
        );
        // A full turn of a holed profile: an outer shell and a void.
        let mut holed = rect(2.0, 0.0, 6.0, 4.0);
        holed.push(Curve2::Circle {
            center: DVec2::new(4.0, 2.0),
            radius: 1.0,
        });
        let (s, _) = rev(&holed, TAU).unwrap();
        assert_eq!(s.lumps.len(), 1);
        assert_eq!(s.lumps[0].shells.len(), 2);
        // The same at 90°: one shell through the caps.
        let (s, _) = rev(&holed, FRAC_PI_2).unwrap();
        assert_eq!(s.lumps[0].shells.len(), 1);
        // A negative angle turns the other way: same volume.
        let (a, _) = rev(&rect(1.0, 0.0, 3.0, 2.0), -FRAC_PI_2).unwrap();
        let v = tessellate_with(&a, 256).volume();
        assert!((v - 8.0 * FRAC_PI_2).abs() < 2e-3 * v);
    }

    #[test]
    fn profiles_that_cannot_be_revolved() {
        assert!(matches!(
            rev(&rect(-1.0, 0.0, 1.0, 1.0), TAU),
            Err(RevolveError::CrossesAxis { .. })
        ));
        assert!(matches!(
            rev(
                &[Curve2::Circle {
                    center: DVec2::new(0.5, 0.0),
                    radius: 1.0
                }],
                TAU
            ),
            Err(RevolveError::CrossesAxis { .. })
        ));
        // A circle that touches the axis: pinched to a point there.
        assert!(matches!(
            rev(
                &[Curve2::Circle {
                    center: DVec2::new(1.0, 0.0),
                    radius: 1.0
                }],
                TAU
            ),
            Err(RevolveError::SpindleTorus { curve: 0 })
        ));
        assert_eq!(
            rev(&rect(1.0, 0.0, 2.0, 1.0), 0.0).unwrap_err(),
            RevolveError::BadAngle
        );
        assert_eq!(
            rev(&rect(1.0, 0.0, 2.0, 1.0), 7.0).unwrap_err(),
            RevolveError::BadAngle
        );
        assert_eq!(
            revolve(
                &xy(),
                &regs(&rect(1.0, 0.0, 2.0, 1.0)),
                DVec2::ZERO,
                DVec2::ZERO,
                1.0
            )
            .unwrap_err(),
            RevolveError::BadAxis
        );
        assert_eq!(
            revolve(&xy(), &[], DVec2::ZERO, DVec2::Y, 1.0).unwrap_err(),
            RevolveError::Empty
        );
    }

    #[test]
    fn axis_anywhere_in_the_plane() {
        // The axis x = 5 along y, the profile on its left (x < 5): mirrored
        // meridian coordinates.
        let curves = rect(1.0, 0.0, 3.0, 2.0);
        let (s, _) = revolve(&xy(), &regs(&curves), DVec2::new(5.0, 0.0), DVec2::Y, PI).unwrap();
        // r ∈ [2, 4]: moment 2·(16 − 4)/2 = 12.
        let v = tessellate_with(&s, 256).volume();
        assert!((v - 12.0 * PI).abs() < 2e-3 * v, "{v}");
        // A tilted plane and axis.
        let f = Frame::new(
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(1.0, 1.0, 0.5),
            DVec3::Z,
        )
        .unwrap();
        let pl = Plane {
            origin: f.origin,
            x: f.x,
            y: f.y,
        };
        let (s, _) = revolve(&pl, &regs(&curves), DVec2::ZERO, DVec2::new(0.0, 1.0), TAU).unwrap();
        let v = tessellate_with(&s, 256).volume();
        assert!((v - 16.0 * PI).abs() < 2e-3 * v, "{v}");
    }

    #[test]
    fn shaft_and_groove_by_booleans() {
        let vol = |s: &Solid| tessellate_with(s, 256).volume();
        // A shaft (revolved rectangle, axis along y) united with a box
        // around its middle.
        let (shaft, _) = rev(&rect(0.0, 0.0, 1.0, 6.0), TAU).unwrap();
        let f = Frame {
            origin: DVec3::new(-2.0, 2.0, -2.0),
            ..Frame::WORLD
        };
        let block = make_box(&f, 4.0, 2.0, 4.0).unwrap();
        let u = boolean(Operation::Unite, &shaft, &block).unwrap();
        let s = u.solid().unwrap();
        crate::check::check_solid(s).unwrap();
        let e = PI * 6.0 + 32.0 - PI * 2.0;
        assert!((vol(s) - e).abs() < 2e-3 * e, "{} vs {e}", vol(s));
        // A groove: a revolved rectangle subtracted from a coaxial cylinder.
        let g = Frame::new(DVec3::ZERO, DVec3::Y, DVec3::X).unwrap();
        let bar = make_cylinder(&g, 2.0, 6.0).unwrap();
        let (groove, _) = rev(&rect(1.5, 2.0, 2.5, 3.0), TAU).unwrap();
        let r = boolean(Operation::Subtract, &bar, &groove).unwrap();
        let s = r.solid().unwrap();
        check_solid_deep(s).unwrap();
        let e = PI * 4.0 * 6.0 - PI * (4.0 - 2.25);
        assert!((vol(s) - e).abs() < 2e-3 * e, "{} vs {e}", vol(s));
        // Marched: a revolved torus crossed by a cylinder off its axis.
        let (ring, _) = rev(
            &[Curve2::Circle {
                center: DVec2::new(3.0, 1.0),
                radius: 1.0,
            }],
            TAU,
        )
        .unwrap();
        let h = Frame::new(DVec3::new(2.6, -5.0, 0.4), DVec3::Y, DVec3::X).unwrap();
        let rod = make_cylinder(&h, 0.5, 10.0).unwrap();
        let (va, vb) = (6.0 * PI * PI, PI * 0.25 * 10.0);
        let vu = vol(boolean(Operation::Unite, &ring, &rod)
            .unwrap()
            .solid()
            .unwrap());
        let vi = vol(boolean(Operation::Intersect, &ring, &rod)
            .unwrap()
            .solid()
            .unwrap());
        assert!((vu + vi - va - vb).abs() < 3e-3 * (va + vb), "{vu} + {vi}");
    }
}
