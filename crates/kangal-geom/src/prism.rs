// SPDX-License-Identifier: AGPL-3.0-or-later
//! Prism: a planar profile swept along the plane normal, or along another
//! direction (an oblique prism, a Pad with a reference direction).
//! The kernel operation behind Pad.
//!
//! Along a direction `d` (unit, `d · n > 0` with `n` the plane normal) the
//! point of the profile at `p` lies at height `h` at `O + p + h·d`: `h` is
//! measured along `d`. The caps stay parallel to the profile plane; a side
//! swept by a line is a plane through the line and `d`; one swept by an arc
//! or a circle is an elliptic cylinder (an [`Surface::Extrusion`] along `d`
//! of the exact rational ellipse the circle projects to along `d`), and
//! one swept by a spline the extrusion along `d` of its projection.

use crate::brep::{CoEdge, Face, Solid};
use crate::bspline::BsplineCurve2;
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::profile::{self, arc_mid, Loop, LoopKind, ProfileFault, Region, Seg};
use crate::spline::PlanarSpline;
use crate::surface::{Cylinder, Surface};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

fn fwd(edge: usize) -> CoEdge {
    CoEdge::fwd(edge)
}

fn rev(edge: usize) -> CoEdge {
    CoEdge::rev(edge)
}

/// The straight edge from vertex `a` to vertex `b`.
fn line(s: &mut Solid, a: usize, b: usize, seam: bool) -> usize {
    let (pa, pb) = (s.vertices[a], s.vertices[b]);
    s.add_edge(
        Curve::Line(Line::through(pa, pb)),
        [0.0, pa.distance(pb)],
        a,
        b,
        seam,
    )
}

fn flip(c: CoEdge) -> CoEdge {
    CoEdge {
        edge: c.edge,
        reversed: !c.reversed,
    }
}

/// The in-plane axes of the circle an arc edge of `ring` lies on, turned so
/// the arc is centred on parameter π: its parameter range then never crosses
/// the period boundary (no wrapping in edge ranges or cylinder parameters).
fn arc_frame(plane: &Plane, ring: &Loop, i: usize) -> (DVec3, DVec3) {
    let n = ring.points.len();
    let Seg::Arc { center, ccw, .. } = ring.segs[i].clone() else {
        return (plane.x, plane.y);
    };
    let (a, b) = (ring.points[i], ring.points[(i + 1) % n]);
    let (from, to) = if ccw { (a, b) } else { (b, a) };
    let mid = arc_mid(center, from, to) - center;
    let x2 = (-mid).normalize_or(DVec2::X);
    let y2 = x2.perp();
    (
        plane.x * x2.x + plane.y * x2.y,
        plane.x * y2.x + plane.y * y2.y,
    )
}

/// Edge `i` of a chain ring at height `h` between the ring's vertices `v`,
/// as a co-edge from corner `i` to corner `i + 1`. Arcs are made along their
/// counter-clockwise direction (`t0 < t1`) and used reversed when the ring
/// runs clockwise around their centre.
fn ring_edge(
    s: &mut Solid,
    plane: &Plane,
    dir: DVec3,
    ring: &Loop,
    i: usize,
    v: &[usize],
    h: f64,
) -> CoEdge {
    let n = ring.points.len();
    let (va, vb) = (v[i], v[(i + 1) % n]);
    match &ring.segs[i] {
        Seg::Line => fwd(line(s, va, vb, false)),
        // The edge runs along the curve's parameter, from its start corner.
        Seg::Spline { curve, reversed } => {
            let spline = PlanarSpline {
                frame: spline_frame(plane, dir, h),
                curve: curve.clone(),
            };
            let (from, to) = if *reversed { (vb, va) } else { (va, vb) };
            let e = s.add_edge(Curve::Spline(spline), curve.domain(), from, to, false);
            if *reversed {
                rev(e)
            } else {
                fwd(e)
            }
        }
        Seg::Arc {
            center,
            radius,
            ccw,
        } => {
            let (center, radius, ccw) = (*center, *radius, *ccw);
            let (x, y) = arc_frame(plane, ring, i);
            let circle = Circle {
                center: at(plane, dir, center, h),
                x,
                y,
                radius,
            };
            let (from, to) = if ccw { (va, vb) } else { (vb, va) };
            let t = |p: DVec3| {
                let d = p - circle.center;
                d.dot(y).atan2(d.dot(x)).rem_euclid(TAU)
            };
            let (t0, t1) = (t(s.vertices[from]), t(s.vertices[to]));
            let e = s.add_edge(Curve::Circle(circle), [t0, t1], from, to, false);
            if ccw {
                fwd(e)
            } else {
                rev(e)
            }
        }
    }
}

/// The frame of the profile plane at height `h` along `dir` (its `Z` the
/// plane normal).
fn spline_frame(plane: &Plane, dir: DVec3, h: f64) -> Frame {
    Frame {
        origin: at(plane, dir, DVec2::ZERO, h),
        x: plane.x,
        y: plane.y,
        z: plane.normal(),
    }
}

/// The point of the profile at `p` moved `h` along `dir`.
fn at(plane: &Plane, dir: DVec3, p: DVec2, h: f64) -> DVec3 {
    plane.point(p, 0.0) + dir * h
}

/// A frame whose `Z` is `dir` (unit), its origin `origin`.
fn frame_along(origin: DVec3, plane: &Plane, dir: DVec3) -> Frame {
    // The plane's x direction made normal to `dir`; it cannot be parallel
    // to `dir` (the caller keeps `dir` off the plane).
    let x = (plane.x - dir * plane.x.dot(dir)).normalize();
    let y = dir.cross(x);
    Frame {
        origin,
        x,
        y,
        z: dir,
    }
}

/// The side of an oblique prism swept by the planar B-spline `curve` (in
/// the frame of `plane`): its projection along `dir` onto the plane through
/// the profile origin normal to `dir`, extruded along `dir`. Projection is
/// affine, so mapping the control points is exact (weights unchanged).
fn oblique_extrusion(plane: &Plane, dir: DVec3, curve: &BsplineCurve2) -> PlanarSpline {
    let origin = plane.point(DVec2::ZERO, 0.0);
    let frame = frame_along(origin, plane, dir);
    let curve = curve.map_points(|p| {
        let q = plane.point(p, 0.0) - origin;
        let q = q - dir * q.dot(dir);
        DVec2::new(q.dot(frame.x), q.dot(frame.y))
    });
    PlanarSpline::new(frame, curve)
}

/// The circle of `radius` about `center` (profile coordinates) with in-plane
/// axes `x`, `y` (unit, 3D), as a full exact ellipse over `[0, 2π]` in the
/// frame of `plane`: what an oblique side of an arc or a circle extrudes.
fn circle_spline(plane: &Plane, center: DVec2, x: DVec3, y: DVec3, radius: f64) -> BsplineCurve2 {
    let to2 = |v: DVec3| DVec2::new(v.dot(plane.x), v.dot(plane.y));
    BsplineCurve2::ellipse_arc(center, to2(x) * radius, to2(y) * radius, 0.0, TAU)
        .expect("a full turn is a valid ellipse")
}

/// What a face of a prism is, in terms of the operation's input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FaceTag {
    /// The cap at `h0`; `outer` lists the curves of its region's outer loop.
    StartCap { outer: Vec<usize> },
    /// The cap at `h1`.
    EndCap { outer: Vec<usize> },
    /// The face swept by input curve `curve`.
    Side { curve: usize },
}

/// Why areas cannot be swept into a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PrismError {
    /// No areas.
    Empty,
    /// The heights are not numbers, or the top is not above the bottom.
    NoHeight,
    /// The direction is no unit vector, or runs along the plane.
    Direction,
    /// An area bounds no solid.
    Profile(ProfileFault),
}

impl std::fmt::Display for PrismError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PrismError::Empty => write!(f, "nothing to extrude"),
            PrismError::NoHeight => write!(f, "the height must not be zero"),
            PrismError::Direction => write!(f, "the direction runs along the profile's plane"),
            PrismError::Profile(fault) => write!(f, "{fault}"),
        }
    }
}

impl std::error::Error for PrismError {}

/// [`prism_along`] for areas from anywhere: what [`prism`] takes for granted
/// is looked at first, and refused where it does not hold.
pub fn checked(
    plane: &Plane,
    regions: &[Region],
    h0: f64,
    h1: f64,
    dir: DVec3,
) -> Result<(Solid, Vec<FaceTag>), PrismError> {
    if regions.is_empty() {
        return Err(PrismError::Empty);
    }
    let high = h1 - h0;
    if !high.is_finite() || high <= tol::LINEAR {
        return Err(PrismError::NoHeight);
    }
    if !((dir.length() - 1.0).abs() < 1e-9 && dir.dot(plane.normal()) > tol::ANGULAR) {
        return Err(PrismError::Direction);
    }
    profile::check(regions).map_err(PrismError::Profile)?;
    Ok(prism_along(plane, regions, h0, h1, dir))
}

/// Builds the solid obtained by sweeping `regions` (in the frame of `plane`)
/// from height `h0` to `h1 > h0` along the plane normal. Returns, for every
/// face of the solid in order, what made it.
///
/// Every region becomes one lump (one closed shell). The caller guarantees
/// `h1 > h0` and regions as made by [`crate::profile::regions`]; the result
/// then passes [`crate::check::check_solid`]. Areas from elsewhere go through
/// [`checked`].
pub fn prism(plane: &Plane, regions: &[Region], h0: f64, h1: f64) -> (Solid, Vec<FaceTag>) {
    prism_along(plane, regions, h0, h1, plane.normal())
}

/// [`prism`] swept along `dir` instead of the plane normal (module
/// documentation): heights are measured along `dir`. The caller gives a
/// unit `dir` with `dir · normal > 0` (well off the plane); the faces and
/// their tags are the same as for [`prism`].
pub fn prism_along(
    plane: &Plane,
    regions: &[Region],
    h0: f64,
    h1: f64,
    dir: DVec3,
) -> (Solid, Vec<FaceTag>) {
    let mut s = Solid::default();
    let mut tags = Vec::new();
    let normal = plane.normal();
    // Along the normal the sides are right cylinders and the extrusions of
    // the curves themselves.
    let oblique = dir.distance(normal) > 1e-12;
    let dir = if oblique { dir } else { normal };
    for region in regions {
        let first_face = s.faces.len();
        let mut bottom_loops = Vec::new();
        let mut top_loops = Vec::new();
        let mut sides = Vec::new();
        let mut side_tags = Vec::new();

        let rings =
            std::iter::once((&region.outer, false)).chain(region.holes.iter().map(|h| (h, true)));
        for (ring, is_hole) in rings {
            match ring.kind {
                LoopKind::Chain => {
                    let n = ring.points.len();
                    let vb: Vec<_> = ring
                        .points
                        .iter()
                        .map(|&p| s.add_vertex(at(plane, dir, p, h0)))
                        .collect();
                    let vt: Vec<_> = ring
                        .points
                        .iter()
                        .map(|&p| s.add_vertex(at(plane, dir, p, h1)))
                        .collect();
                    // Ring edge i as a co-edge running from corner i to i + 1.
                    let cb: Vec<_> = (0..n)
                        .map(|i| ring_edge(&mut s, plane, dir, ring, i, &vb, h0))
                        .collect();
                    let ct: Vec<_> = (0..n)
                        .map(|i| ring_edge(&mut s, plane, dir, ring, i, &vt, h1))
                        .collect();
                    // A single closed spline: its vertical edge is the seam of
                    // the periodic side face.
                    let ev: Vec<_> = (0..n).map(|i| line(&mut s, vb[i], vt[i], n == 1)).collect();
                    for i in 0..n {
                        let j = (i + 1) % n;
                        side_tags.push(FaceTag::Side { curve: ring.src[i] });
                        let (surface, reversed) = match ring.segs[i].clone() {
                            // Material lies to the left of the ring direction, so
                            // the outward normal is `direction x plane normal`.
                            // Oblique, `y` is the sweep direction made normal
                            // to the line: still on the outward side.
                            Seg::Line => {
                                let along = (s.vertices[vb[j]] - s.vertices[vb[i]]).normalize();
                                let y = (dir - along * dir.dot(along)).normalize();
                                let surface = Surface::Plane(Plane {
                                    origin: s.vertices[vb[i]],
                                    x: along,
                                    y,
                                });
                                (surface, false)
                            }
                            // Running counter-clockwise around the centre, the
                            // material is inside the circle: the outward normal
                            // points away from the axis. Clockwise, it is
                            // outside and the face looks at the axis.
                            Seg::Arc {
                                center,
                                radius,
                                ccw,
                            } => {
                                let (x, y) = arc_frame(plane, ring, i);
                                let surface = if oblique {
                                    let c = circle_spline(plane, center, x, y, radius);
                                    Surface::Extrusion(oblique_extrusion(plane, dir, &c))
                                } else {
                                    Surface::Cylinder(Cylinder {
                                        frame: Frame {
                                            origin: plane.point(center, h0),
                                            x,
                                            y,
                                            z: normal,
                                        },
                                        radius,
                                    })
                                };
                                (surface, !ccw)
                            }
                            // The extrusion's normal is on the right of its
                            // curve: outward when the ring runs along it.
                            Seg::Spline { curve, reversed } => {
                                let surface = if oblique {
                                    Surface::Extrusion(oblique_extrusion(plane, dir, &curve))
                                } else {
                                    Surface::Extrusion(PlanarSpline {
                                        frame: spline_frame(plane, dir, h0),
                                        curve,
                                    })
                                };
                                (surface, reversed)
                            }
                        };
                        sides.push(Face {
                            surface,
                            reversed,
                            loops: vec![vec![cb[i], fwd(ev[j]), flip(ct[i]), rev(ev[i])]],
                        });
                    }
                    bottom_loops.push((0..n).rev().map(|i| flip(cb[i])).collect());
                    top_loops.push(ct.clone());
                }
                // Oblique, a circle sweeps an elliptic cylinder given as an
                // extrusion: two half faces meeting along two lines, so
                // that no face needs a seam on a spline surface.
                LoopKind::Circle { center, radius } if oblique => {
                    let ends = [
                        center + DVec2::new(radius, 0.0),
                        center - DVec2::new(radius, 0.0),
                    ];
                    let vb = ends.map(|p| s.add_vertex(at(plane, dir, p, h0)));
                    let vt = ends.map(|p| s.add_vertex(at(plane, dir, p, h1)));
                    let circle = |h: f64| {
                        Curve::Circle(Circle {
                            center: at(plane, dir, center, h),
                            x: plane.x,
                            y: plane.y,
                            radius,
                        })
                    };
                    // Half k runs counter-clockwise from end k to end 1 - k.
                    let cb = [
                        s.add_edge(circle(h0), [0.0, PI], vb[0], vb[1], false),
                        s.add_edge(circle(h0), [PI, TAU], vb[1], vb[0], false),
                    ];
                    let ct = [
                        s.add_edge(circle(h1), [0.0, PI], vt[0], vt[1], false),
                        s.add_edge(circle(h1), [PI, TAU], vt[1], vt[0], false),
                    ];
                    let up = [
                        line(&mut s, vb[0], vt[0], false),
                        line(&mut s, vb[1], vt[1], false),
                    ];
                    for k in 0..2 {
                        let (a, b) = (k, 1 - k);
                        side_tags.push(FaceTag::Side { curve: ring.src[0] });
                        // Each half's ellipse has the half's middle at
                        // parameter π, so its range never wraps (as an
                        // arc's, `arc_frame`).
                        let middle = if k == 0 { plane.y } else { -plane.y };
                        let x = -middle;
                        let y = normal.cross(x);
                        let c = circle_spline(plane, center, x, y, radius);
                        let surface = Surface::Extrusion(oblique_extrusion(plane, dir, &c));
                        // Material inside the circle for an outer boundary,
                        // outside it for a hole (the face reversed).
                        sides.push(if is_hole {
                            Face {
                                surface,
                                reversed: true,
                                loops: vec![vec![fwd(up[a]), fwd(ct[k]), rev(up[b]), rev(cb[k])]],
                            }
                        } else {
                            Face {
                                surface,
                                reversed: false,
                                loops: vec![vec![fwd(cb[k]), fwd(up[b]), rev(ct[k]), rev(up[a])]],
                            }
                        });
                    }
                    if is_hole {
                        bottom_loops.push(vec![fwd(cb[0]), fwd(cb[1])]);
                        top_loops.push(vec![rev(ct[1]), rev(ct[0])]);
                    } else {
                        bottom_loops.push(vec![rev(cb[1]), rev(cb[0])]);
                        top_loops.push(vec![fwd(ct[0]), fwd(ct[1])]);
                    }
                }
                LoopKind::Circle { center, radius } => {
                    let start = center + DVec2::new(radius, 0.0);
                    let (vb, vt) = (
                        s.add_vertex(at(plane, dir, start, h0)),
                        s.add_vertex(at(plane, dir, start, h1)),
                    );
                    // Both circles run counter-clockwise around the plane
                    // normal, for outer boundaries and holes alike.
                    let circle = |h: f64| {
                        Curve::Circle(Circle {
                            center: at(plane, dir, center, h),
                            x: plane.x,
                            y: plane.y,
                            radius,
                        })
                    };
                    let cb = s.add_edge(circle(h0), [0.0, TAU], vb, vb, false);
                    let ct = s.add_edge(circle(h1), [0.0, TAU], vt, vt, false);
                    let seam = line(&mut s, vb, vt, true);
                    side_tags.push(FaceTag::Side { curve: ring.src[0] });
                    let surface = if oblique {
                        let c = circle_spline(plane, center, plane.x, plane.y, radius);
                        Surface::Extrusion(oblique_extrusion(plane, dir, &c))
                    } else {
                        Surface::Cylinder(Cylinder {
                            frame: Frame {
                                origin: plane.point(center, h0),
                                x: plane.x,
                                y: plane.y,
                                z: normal,
                            },
                            radius,
                        })
                    };
                    // Material on the left of every co-edge: inside the circle
                    // for an outer boundary, outside it for a hole (whose
                    // cylinder face is reversed: its normal points at the axis).
                    if is_hole {
                        sides.push(Face {
                            surface,
                            reversed: true,
                            loops: vec![vec![fwd(seam), fwd(ct), rev(seam), rev(cb)]],
                        });
                        bottom_loops.push(vec![fwd(cb)]);
                        top_loops.push(vec![rev(ct)]);
                    } else {
                        sides.push(Face {
                            surface,
                            reversed: false,
                            loops: vec![vec![fwd(cb), fwd(seam), rev(ct), rev(seam)]],
                        });
                        bottom_loops.push(vec![rev(cb)]);
                        top_loops.push(vec![fwd(ct)]);
                    }
                }
            }
        }

        s.faces.push(Face {
            surface: Surface::Plane(Plane {
                origin: at(plane, dir, DVec2::ZERO, h0),
                x: plane.y,
                y: plane.x,
            }),
            reversed: false,
            loops: bottom_loops,
        });
        s.faces.push(Face {
            surface: Surface::Plane(Plane {
                origin: at(plane, dir, DVec2::ZERO, h1),
                x: plane.x,
                y: plane.y,
            }),
            reversed: false,
            loops: top_loops,
        });
        s.faces.extend(sides);
        s.add_lump((first_face..s.faces.len()).collect());
        let mut outer = region.outer.src.clone();
        outer.sort_unstable();
        outer.dedup();
        tags.push(FaceTag::StartCap {
            outer: outer.clone(),
        });
        tags.push(FaceTag::EndCap { outer });
        tags.extend(side_tags);
    }
    debug_assert_eq!(tags.len(), s.faces.len());
    (s, tags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check_solid;
    use crate::profile::tests::rect;
    use crate::profile::{area, circle_points, find_loops, regions, Curve2};
    use crate::tess::tessellate;
    use crate::tess::tests::assert_watertight;

    #[test]
    fn what_bounds_no_solid_is_refused() {
        let regs = regions(&find_loops(&rect(0.0, 0.0, 40.0, 20.0), 1e-6));
        let made = |regs: &[Region], h, dir| checked(&Plane::XY, regs, 0.0, h, dir).map(|_| ());
        assert_eq!(made(&regs, 10.0, DVec3::Z), Ok(()));
        for h in [0.0, -10.0, f64::NAN] {
            assert_eq!(made(&regs, h, DVec3::Z), Err(PrismError::NoHeight));
        }
        assert_eq!(made(&regs, 10.0, DVec3::X), Err(PrismError::Direction));
        assert_eq!(made(&[], 10.0, DVec3::Z), Err(PrismError::Empty));
        let mut bow = regs.clone();
        bow[0].outer.points.swap(1, 2);
        let refused = made(&bow, 10.0, DVec3::Z);
        assert!(
            matches!(refused, Err(PrismError::Profile(_))),
            "{refused:?}"
        );
    }

    #[test]
    fn adjacency_of_a_block() {
        let regs = regions(&find_loops(&rect(0.0, 0.0, 40.0, 20.0), 1e-6));
        let (s, tags) = prism(&Plane::XY, &regs, 0.0, 10.0);
        for e in 0..s.edges.len() {
            let faces = s.edge_faces(e);
            assert_eq!(faces.len(), 2, "edge {e}");
            assert_ne!(faces[0], faces[1]);
        }
        for v in 0..s.vertices.len() {
            let faces = s.vertex_faces(v);
            assert_eq!(faces.len(), 3, "vertex {v}");
            let caps = faces
                .iter()
                .filter(|&&f| matches!(tags[f], FaceTag::StartCap { .. } | FaceTag::EndCap { .. }))
                .count();
            assert_eq!(caps, 1);
        }
    }

    #[test]
    fn block_has_box_topology() {
        let regs = regions(&find_loops(&rect(0.0, 0.0, 40.0, 20.0), 1e-6));
        let (s, _) = prism(&Plane::XY, &regs, 0.0, 10.0);
        assert_eq!((s.vertices.len(), s.edges.len(), s.faces.len()), (8, 12, 6));
        assert_eq!(s.euler(), 2);
        assert!(s.is_closed());
        assert_eq!(check_solid(&s), Ok(()));
    }

    #[test]
    fn cylinder_has_three_faces() {
        let c = [Curve2::Circle {
            center: DVec2::ZERO,
            radius: 5.0,
        }];
        let (s, _) = prism(&Plane::XY, &regions(&find_loops(&c, 1e-6)), 0.0, 10.0);
        assert_eq!((s.vertices.len(), s.edges.len(), s.faces.len()), (2, 3, 3));
        assert_eq!(s.euler(), 2);
        assert!(s.is_closed());
        assert_eq!(check_solid(&s), Ok(()));
    }

    #[test]
    fn plate_with_holes_is_closed_with_exact_volume_on_every_plane() {
        let mut c = rect(0.0, 0.0, 100.0, 50.0);
        c.push(Curve2::Circle {
            center: DVec2::new(25.0, 25.0),
            radius: 10.0,
        });
        c.extend(rect(60.0, 15.0, 85.0, 35.0));
        let regs = regions(&find_loops(&c, 1e-6));
        let expected = (5000.0 - area(&circle_points(DVec2::ZERO, 10.0)) - 500.0) * 20.0;
        for plane in [Plane::XY, Plane::YZ, Plane::ZX] {
            let (s, tags) = prism(&plane, &regs, -5.0, 15.0);
            assert_eq!(s.euler(), -2, "two through holes = genus 2");
            // 4 + 4 sides, 1 cylinder, 2 caps; every input curve sweeps exactly one face.
            assert_eq!(tags.len(), s.faces.len());
            let mut swept: Vec<usize> = tags
                .iter()
                .filter_map(|t| match t {
                    FaceTag::Side { curve } => Some(*curve),
                    _ => None,
                })
                .collect();
            swept.sort_unstable();
            assert_eq!(swept, (0..c.len()).collect::<Vec<_>>());
            assert!(tags.contains(&FaceTag::StartCap {
                outer: vec![0, 1, 2, 3]
            }));
            assert!(s.is_closed());
            assert_eq!(check_solid(&s), Ok(()));
            let mesh = tessellate(&s);
            assert_watertight(&mesh);
            assert!(
                (mesh.volume() - expected).abs() < 1e-6,
                "volume {}",
                mesh.volume()
            );
        }
    }

    /// Circle holes are oriented against outer circles (clockwise in the caps),
    /// which `is_closed` cannot see.
    #[test]
    fn circle_holes_run_clockwise_seen_from_outside() {
        let mut c = rect(0.0, 0.0, 40.0, 40.0);
        c.push(Curve2::Circle {
            center: DVec2::new(20.0, 20.0),
            radius: 5.0,
        });
        let (s, _) = prism(&Plane::XY, &regions(&find_loops(&c, 1e-6)), 0.0, 10.0);
        assert_eq!(check_solid(&s), Ok(()));
        let top = &s.faces[1];
        let samples = crate::uv::edge_samples(&s, 64);
        let hole = crate::uv::loop_uv(top, &top.loops[1], &samples).unwrap();
        assert!(crate::uv::signed_area(&hole) < 0.0);
        let cylinder = s
            .faces
            .iter()
            .find(|f| !matches!(f.surface, Surface::Plane(_)));
        assert!(
            cylinder.unwrap().reversed,
            "the hole's face looks at the axis"
        );
    }

    #[test]
    fn several_regions_and_islands_are_separate_lumps() {
        let mut c = rect(0.0, 0.0, 100.0, 100.0);
        c.extend(rect(20.0, 20.0, 80.0, 80.0));
        c.extend(rect(40.0, 40.0, 60.0, 60.0));
        c.push(Curve2::Circle {
            center: DVec2::new(150.0, 50.0),
            radius: 20.0,
        });
        c.push(Curve2::Circle {
            center: DVec2::new(150.0, 50.0),
            radius: 8.0,
        });
        c.push(Curve2::Circle {
            center: DVec2::new(10.0, 10.0),
            radius: 4.0,
        });
        let regs = regions(&find_loops(&c, 1e-6));
        assert_eq!(regs.len(), 3);
        let (s, tags) = prism(&Plane::ZX, &regs, 0.0, 7.0);
        assert_eq!(tags.len(), s.faces.len());
        assert_eq!(s.lumps.len(), 3);
        assert_eq!(check_solid(&s), Ok(()));
        // Frame with a square hole and a round hole (genus 2), island, ring.
        let mut chi: Vec<i64> = (0..3).map(|sh| s.shell_euler(sh)).collect();
        chi.sort_unstable();
        assert_eq!(chi, vec![-2, 0, 2]);
        let mesh = tessellate(&s);
        assert_watertight(&mesh);
        let ring = area(&circle_points(DVec2::ZERO, 20.0)) - area(&circle_points(DVec2::ZERO, 8.0));
        let disc = area(&circle_points(DVec2::ZERO, 4.0));
        let expected = (10000.0 - 3600.0 - disc + 400.0 + ring) * 7.0;
        assert!((mesh.volume() - expected).abs() < 1e-6, "{}", mesh.volume());
    }

    fn arc(center: (f64, f64), start: (f64, f64), end: (f64, f64)) -> Curve2 {
        Curve2::Arc {
            center: DVec2::new(center.0, center.1),
            start: DVec2::new(start.0, start.1),
            end: DVec2::new(end.0, end.1),
        }
    }

    fn seg(a: (f64, f64), b: (f64, f64)) -> Curve2 {
        Curve2::Line {
            a: DVec2::new(a.0, a.1),
            b: DVec2::new(b.0, b.1),
        }
    }

    /// A slot of straight length `l` and end radius `r` centred at `(x, y)`.
    pub fn slot(x: f64, y: f64, l: f64, r: f64) -> Vec<Curve2> {
        let h = l / 2.0;
        vec![
            seg((x - h, y - r), (x + h, y - r)),
            arc((x + h, y), (x + h, y - r), (x + h, y + r)),
            // Drawn backwards: chains follow curves either way.
            seg((x - h, y + r), (x + h, y + r)),
            arc((x - h, y), (x - h, y + r), (x - h, y - r)),
        ]
    }

    /// A rectangle `w x h` from `(x, y)` with corners rounded to `r`.
    pub fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> Vec<Curve2> {
        let (x1, y1) = (x + w, y + h);
        vec![
            seg((x + r, y), (x1 - r, y)),
            arc((x1 - r, y + r), (x1 - r, y), (x1, y + r)),
            seg((x1, y + r), (x1, y1 - r)),
            arc((x1 - r, y1 - r), (x1, y1 - r), (x1 - r, y1)),
            seg((x1 - r, y1), (x + r, y1)),
            arc((x + r, y1 - r), (x + r, y1), (x, y1 - r)),
            seg((x, y1 - r), (x, y + r)),
            arc((x + r, y + r), (x, y + r), (x + r, y)),
        ]
    }

    /// A D: the arc from `-angle` to `angle` (radians) around `(x, y)`,
    /// closed by its chord.
    pub fn d_shape(x: f64, y: f64, r: f64, angle: f64) -> Vec<Curve2> {
        let p = |a: f64| (x + r * a.cos(), y + r * a.sin());
        vec![arc((x, y), p(-angle), p(angle)), seg(p(angle), p(-angle))]
    }

    /// Checks the prism of `curves`: valid, the expected Euler
    /// characteristic and lumps, one face per curve plus caps, and a mesh
    /// volume within the chord error of the analytic one.
    fn check_prism(name: &str, curves: &[Curve2], area: f64, euler: i64, lumps: usize) {
        let regs = regions(&find_loops(curves, 1e-6));
        let exact: f64 = regs
            .iter()
            .map(|r| r.outer.exact_area() + r.holes.iter().map(Loop::exact_area).sum::<f64>())
            .sum();
        assert!(
            (exact - area).abs() < 1e-9 * area.max(1.0),
            "{name}: area {exact}"
        );
        for plane in [Plane::XY, Plane::YZ, Plane::ZX] {
            let (s, tags) = prism(&plane, &regs, -2.0, 5.0);
            assert_eq!(check_solid(&s), Ok(()), "{name}");
            assert!(s.is_closed(), "{name}");
            assert_eq!(s.euler(), euler, "{name}");
            assert_eq!(s.lumps.len(), lumps, "{name}");
            let mut swept: Vec<usize> = tags
                .iter()
                .filter_map(|t| match t {
                    FaceTag::Side { curve } => Some(*curve),
                    _ => None,
                })
                .collect();
            swept.sort_unstable();
            assert_eq!(swept, (0..curves.len()).collect::<Vec<_>>(), "{name}");
            for n in [64, 256] {
                let mesh = crate::tess::tessellate_with(&s, n);
                assert_watertight(&mesh);
                // The mesh lies inside every arc by at most the sagitta of one
                // segment: the volume error is at most boundary length x
                // sagitta x height (radii here are at most 20).
                let boundary: f64 = regs
                    .iter()
                    .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
                    .map(|l| {
                        let o = l.outline();
                        (0..o.len())
                            .map(|i| o[i].distance(o[(i + 1) % o.len()]))
                            .sum::<f64>()
                    })
                    .sum();
                let sagitta = 20.0 * (1.0 - (std::f64::consts::PI / n as f64).cos());
                let error = (mesh.volume() - area * 7.0).abs();
                assert!(
                    error <= boundary * sagitta * 7.0 + 1e-9,
                    "{name} n={n}: volume {} vs {}",
                    mesh.volume(),
                    area * 7.0
                );
            }
        }
    }

    fn turned(c: Vec<Curve2>) -> Vec<Curve2> {
        c.into_iter()
            .map(|k| match k {
                Curve2::Line { a, b } => Curve2::Line {
                    a: a.perp(),
                    b: b.perp(),
                },
                Curve2::Arc { center, start, end } => Curve2::Arc {
                    center: center.perp(),
                    start: start.perp(),
                    end: end.perp(),
                },
                other => other,
            })
            .collect()
    }

    #[test]
    fn prisms_of_profiles_with_arcs_are_valid_with_the_right_volume() {
        use std::f64::consts::PI;
        let slot_area = 300.0 + 25.0 * PI;
        check_prism("slot", &slot(0.0, 0.0, 30.0, 5.0), slot_area, 2, 1);
        check_prism(
            "slot along y",
            &turned(slot(3.0, 1.0, 30.0, 5.0)),
            slot_area,
            2,
            1,
        );
        check_prism(
            "rounded rectangle",
            &rounded(0.0, 0.0, 40.0, 20.0, 4.0),
            800.0 - (4.0 - PI) * 16.0,
            2,
            1,
        );
        check_prism(
            "half disc",
            &d_shape(0.0, 0.0, 10.0, PI / 2.0),
            50.0 * PI,
            2,
            1,
        );
        let t = 4.0 * PI / 3.0;
        check_prism(
            "D larger than a half disc",
            &d_shape(3.0, -2.0, 10.0, t / 2.0),
            100.0 * (t - t.sin()) / 2.0,
            2,
            1,
        );
        let t = PI / 3.0;
        check_prism(
            "thin D",
            &turned(d_shape(0.0, 0.0, 20.0, t / 2.0)),
            400.0 * (t - t.sin()) / 2.0,
            2,
            1,
        );
        check_prism(
            "two half circles",
            &[
                arc((0.0, 0.0), (5.0, 0.0), (-5.0, 0.0)),
                arc((0.0, 0.0), (-5.0, 0.0), (5.0, 0.0)),
            ],
            25.0 * PI,
            2,
            1,
        );
    }

    #[test]
    fn profiles_with_arcs_cut_holes_and_islands() {
        use std::f64::consts::PI;
        let mut c = rect(-50.0, -30.0, 50.0, 30.0);
        c.extend(slot(-25.0, 10.0, 20.0, 4.0));
        c.extend(rounded(5.0, -20.0, 30.0, 15.0, 3.0));
        c.extend(d_shape(-25.0, -15.0, 8.0, PI / 2.0));
        let holes = (160.0 + 16.0 * PI) + (450.0 - (4.0 - PI) * 9.0) + 32.0 * PI;
        check_prism("plate with three holes", &c, 6000.0 - holes, -4, 1);
        // An island (a slot) inside a rounded hole: a second lump.
        let mut c = rounded(0.0, 0.0, 60.0, 40.0, 5.0);
        c.extend(rounded(10.0, 10.0, 40.0, 20.0, 4.0));
        c.extend(slot(30.0, 20.0, 10.0, 3.0));
        let outer = 2400.0 - (4.0 - PI) * 25.0;
        let hole = 800.0 - (4.0 - PI) * 16.0;
        let island = 60.0 + 9.0 * PI;
        check_prism("frame with an island", &c, outer - hole + island, 2, 2);
    }

    #[test]
    fn points_and_closed_arcs_make_no_loops() {
        let c = [
            Curve2::Point { p: DVec2::ZERO },
            arc((0.0, 0.0), (5.0, 0.0), (5.0, 0.0)),
        ];
        assert!(find_loops(&c, 1e-6).is_empty());
    }

    /// Oblique prisms: heights along the direction, so a block swept 10 along
    /// (1, 0, 1) holds 40·20·10·cos 45° (the reference value 5656.854 for this pad,
    /// k3_pad_oblique_direction); round sides are elliptic cylinders, exact to
    /// the mesh-free volume of a sheared cylinder.
    #[test]
    fn oblique_prisms_of_lines_arcs_circles_and_splines_are_valid() {
        use std::f64::consts::{FRAC_1_SQRT_2, PI};
        let dir = DVec3::new(1.0, 0.0, 1.0).normalize();
        let regs = regions(&find_loops(&rect(0.0, 0.0, 40.0, 20.0), 1e-6));
        let (s, tags) = prism_along(&Plane::XY, &regs, 0.0, 10.0, dir);
        assert_eq!(tags.len(), 6);
        assert_eq!(check_solid(&s), Ok(()));
        let v = crate::measure::solid_properties(&s).unwrap().volume;
        assert!((v - 8000.0 * FRAC_1_SQRT_2).abs() < 1e-9, "{v}");

        // A plate with a round hole and a slot, swept along a direction
        // leaning two ways, on every origin plane.
        let mut c = rect(-30.0, -20.0, 30.0, 20.0);
        c.push(Curve2::Circle {
            center: DVec2::new(-12.0, 0.0),
            radius: 5.0,
        });
        c.extend(slot(10.0, 0.0, 12.0, 4.0));
        let regs = regions(&find_loops(&c, 1e-6));
        let area = 2400.0 - 25.0 * PI - (96.0 + 16.0 * PI);
        for plane in [Plane::XY, Plane::YZ, Plane::ZX] {
            let n = plane.normal();
            let dir = (n + plane.x * 0.5 - plane.y * 0.3).normalize();
            let (s, tags) = prism_along(&plane, &regs, -3.0, 9.0, dir);
            assert_eq!(tags.len(), s.faces.len());
            assert_eq!(check_solid(&s), Ok(()), "{plane:?}");
            let v = crate::measure::solid_properties(&s).unwrap().volume;
            let expected = area * 12.0 * dir.dot(n);
            assert!((v - expected).abs() < 1e-6 * expected, "{v} vs {expected}");
            let mesh = tessellate(&s);
            assert_watertight(&mesh);
            assert!((mesh.volume() - expected).abs() < 1e-2 * expected);
        }

        // A lone circle (one seam) and a spline profile.
        let c = [Curve2::Circle {
            center: DVec2::new(3.0, 4.0),
            radius: 6.0,
        }];
        let (s, _) = prism_along(&Plane::XY, &regions(&find_loops(&c, 1e-6)), 0.0, 20.0, dir);
        assert_eq!(check_solid(&s), Ok(()));
        let v = crate::measure::solid_properties(&s).unwrap().volume;
        assert!((v - 36.0 * PI * 20.0 * FRAC_1_SQRT_2).abs() < 1e-6, "{v}");
    }
}
