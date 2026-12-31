// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfer tests (docs/design/chamfer.md §6).

use super::*;
use crate::boolean::{intersect, subtract, unite, BooleanError};
use crate::check::check_solid_deep;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere};
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use crate::testing::random_frame;
use crate::testing::Lcg;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

pub(super) fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    make_box(&at(o[0], o[1], o[2]), d[0], d[1], d[2]).unwrap()
}

pub(super) fn cyl(o: [f64; 3], r: f64, h: f64) -> Solid {
    make_cylinder(&at(o[0], o[1], o[2]), r, h).unwrap()
}

fn solid_of(r: Result<BooleanResult, BooleanError>) -> Solid {
    match r.unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    }
}

fn v3(p: [f64; 3]) -> DVec3 {
    DVec3::from(p)
}

/// The straight edge from `a` to `b` (either direction).
pub(super) fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
    let (a, b) = (v3(a), v3(b));
    let near = |p: DVec3, q: DVec3| (p - q).length() < 1e-6;
    (0..s.edges.len())
        .find(|&e| {
            let (p, q) = (s.vertices[s.edges[e].start], s.vertices[s.edges[e].end]);
            matches!(s.edges[e].curve, Curve::Line(_))
                && ((near(p, a) && near(q, b)) || (near(p, b) && near(q, a)))
        })
        .unwrap_or_else(|| panic!("no edge {a} – {b}"))
}

/// The circle edge of `radius` whose centre is at `center`.
pub(super) fn circle(s: &Solid, center: [f64; 3], radius: f64) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| match s.edges[e].curve {
            Curve::Circle(c) => {
                (c.center - v3(center)).length() < 1e-6 && (c.radius - radius).abs() < 1e-6
            }
            _ => false,
        })
        .expect("no such circle")
}

/// The planar face with outward normal `n` through `p`.
pub(super) fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    (0..s.faces.len())
        .find(|&f| match s.faces[f].plane() {
            Some(pl) => {
                pl.normal().dot(v3(n)) > 1.0 - 1e-9
                    && pl.normal().dot(v3(p) - pl.origin).abs() < 1e-9
            }
            None => false,
        })
        .expect("no such face")
}

fn volume(s: &Solid) -> f64 {
    tessellate_with(s, 512).volume()
}

/// Every property a chamfered solid must have; returns its volume.
pub(super) fn valid(r: &Chamfered) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    let mesh = tessellate_with(s, 128);
    assert_watertight(&mesh);
    volume(s)
}

pub(super) fn count(r: &Chamfered, pred: impl Fn(&ChamferFace) -> bool) -> usize {
    r.faces.iter().filter(|f| pred(f)).count()
}

pub(super) fn chamfers(r: &Chamfered) -> usize {
    count(r, |f| matches!(f, ChamferFace::Chamfer { .. }))
}

fn corners(r: &Chamfered) -> usize {
    count(r, |f| matches!(f, ChamferFace::Corner { .. }))
}

pub(super) fn close(a: f64, b: f64, rel: f64) {
    assert!(
        (a - b).abs() <= rel * b.abs().max(1.0),
        "{a} != {b} (rel {})",
        (a - b).abs() / b.abs()
    );
}

const PLANAR: f64 = 1e-9;
const CURVED: f64 = 1e-4;

#[test]
fn one_edge_of_a_box_symmetric() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(1.5)).unwrap();
    close(valid(&r), 480.0 - 1.5 * 1.5 / 2.0 * 10.0, PLANAR);
    let st = &r.solid;
    assert_eq!(
        (st.vertices.len(), st.edges.len(), st.faces.len()),
        (10, 15, 7)
    );
    assert_eq!(st.euler(), 2);
    assert_eq!(chamfers(&r), 1);
    assert_eq!(r.edges, vec![e]);
    // Top, front and the two end faces are trimmed; bottom and back are not.
    let top = plane_face(&s, [0.0, 0.0, 6.0], [0.0, 0.0, 1.0]);
    let back = plane_face(&s, [0.0, 8.0, 0.0], [0.0, 1.0, 0.0]);
    for f in &r.faces {
        if let ChamferFace::Input { face, modified } = f {
            if *face == top {
                assert!(modified);
            }
            if *face == back {
                assert!(!modified);
            }
        }
    }
}

#[test]
fn two_lengths_follow_the_reference_face() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let top = plane_face(&s, [0.0, 0.0, 6.0], [0.0, 0.0, 1.0]);
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    for (reference, on_top) in [(top, 2.0), (front, 0.5)] {
        let spec = ChamferSpec::lengths(2.0, 0.5).with_reference(reference);
        let r = chamfer(&s, &[e], &spec).unwrap();
        close(valid(&r), 480.0 - 2.0 * 0.5 / 2.0 * 10.0, PLANAR);
        // The chamfer line on the top face is `on_top` from the edge.
        let p = DVec3::new(0.0, on_top, 6.0);
        assert!(r.solid.vertices.iter().any(|v| (*v - p).length() < 1e-9));
    }
    // A reference face away from the edge.
    let bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let spec = ChamferSpec::lengths(2.0, 0.5).with_reference(bottom);
    assert!(matches!(
        chamfer(&s, &[e], &spec),
        Err(ChamferError::ReferenceNotAdjacent { .. })
    ));
}

#[test]
fn length_and_angle() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let top = plane_face(&s, [0.0, 0.0, 6.0], [0.0, 0.0, 1.0]);
    let a = 30f64.to_radians();
    let spec = ChamferSpec::length_angle(2.0, a).with_reference(top);
    let r = chamfer(&s, &[e], &spec).unwrap();
    let l2 = 2.0 * a.tan();
    close(valid(&r), 480.0 - 2.0 * l2 / 2.0 * 10.0, PLANAR);
    let p = DVec3::new(0.0, 0.0, 6.0 - l2);
    assert!(r.solid.vertices.iter().any(|v| (*v - p).length() < 1e-9));
    // 90° + 90° leaves no triangle.
    let spec = ChamferSpec::length_angle(2.0, 90f64.to_radians());
    assert!(matches!(
        chamfer(&s, &[e], &spec),
        Err(ChamferError::Unsupported { .. })
    ));
}

#[test]
fn three_edges_at_a_corner_make_a_triangle() {
    let (a, b, c, d) = (10.0, 8.0, 6.0, 1.0);
    let s = bx([0.0; 3], [a, b, c]);
    let edges = [
        edge(&s, [0.0, 0.0, 0.0], [a, 0.0, 0.0]),
        edge(&s, [0.0, 0.0, 0.0], [0.0, b, 0.0]),
        edge(&s, [0.0, 0.0, 0.0], [0.0, 0.0, c]),
    ];
    let r = chamfer(&s, &edges, &ChamferSpec::symmetric(d)).unwrap();
    close(
        valid(&r),
        a * b * c - d * d * (a + b + c) / 2.0 + 2.0 * d * d * d / 3.0,
        PLANAR,
    );
    assert_eq!(r.solid.faces.len(), 10);
    assert_eq!(r.solid.euler(), 2);
    assert_eq!(chamfers(&r), 3);
    assert_eq!(corners(&r), 1);
    let f = r
        .faces
        .iter()
        .position(|f| matches!(f, ChamferFace::Corner { .. }))
        .unwrap();
    assert_eq!(r.solid.faces[f].loops[0].len(), 3);
    // The triangle's corners are the face corners (d, d) on each face.
    for p in [[d, d, 0.0], [d, 0.0, d], [0.0, d, d]] {
        assert!(r
            .solid
            .vertices
            .iter()
            .any(|v| (*v - v3(p)).length() < 1e-9));
    }
}

#[test]
fn two_edges_at_a_corner_are_mitred() {
    let (a, b, c, d) = (10.0, 8.0, 6.0, 1.0);
    let s = bx([0.0; 3], [a, b, c]);
    let edges = [
        edge(&s, [0.0, 0.0, 0.0], [a, 0.0, 0.0]),
        edge(&s, [0.0, 0.0, 0.0], [0.0, b, 0.0]),
    ];
    let r = chamfer(&s, &edges, &ChamferSpec::symmetric(d)).unwrap();
    close(
        valid(&r),
        a * b * c - d * d * (a + b) / 2.0 + d * d * d / 3.0,
        PLANAR,
    );
    assert_eq!(r.solid.faces.len(), 8);
    assert_eq!(corners(&r), 0);
}

#[test]
fn every_edge_of_a_cube() {
    let (l, d) = (10.0, 1.5);
    let s = bx([0.0; 3], [l, l, l]);
    let all: Vec<EdgeId> = (0..s.edges.len()).collect();
    let r = chamfer(&s, &all, &ChamferSpec::symmetric(d)).unwrap();
    close(
        valid(&r),
        l * l * l - 6.0 * d * d * l + 16.0 * d * d * d / 3.0,
        PLANAR,
    );
    assert_eq!(r.solid.faces.len(), 26);
    assert_eq!(chamfers(&r), 12);
    assert_eq!(corners(&r), 8);
    assert_eq!(r.solid.euler(), 2);
}

/// An L: a floor `[0,10] × [0,10] × [0,2]` and a wall `[0,2] × [0,10] × [0,10]`.
fn l_shape() -> Solid {
    solid_of(unite(
        &bx([0.0; 3], [10.0, 10.0, 2.0]),
        &bx([0.0; 3], [2.0, 10.0, 10.0]),
    ))
}

#[test]
fn a_concave_edge_adds_material() {
    let s = l_shape();
    let v0 = volume(&s);
    let e = edge(&s, [2.0, 0.0, 2.0], [2.0, 10.0, 2.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(1.0)).unwrap();
    close(valid(&r), v0 + 0.5 * 10.0, PLANAR);
    assert_eq!(chamfers(&r), 1);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 1);
}

#[test]
fn a_convex_edge_ending_at_a_concave_vertex() {
    let s = l_shape();
    let v0 = volume(&s);
    let e = edge(&s, [2.0, 0.0, 2.0], [10.0, 0.0, 2.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(1.0)).unwrap();
    close(valid(&r), v0 - 0.5 * 8.0, PLANAR);
    // The wall face grew by the end triangle: it is still one face.
    assert_eq!(r.solid.faces.len(), s.faces.len() + 1);
}

#[test]
fn rim_of_a_hole() {
    let (r0, d, h) = (3.0, 1.0, 4.0);
    let s = solid_of(subtract(
        &bx([-10.0, -10.0, 0.0], [20.0, 20.0, h]),
        &cyl([0.0, 0.0, -1.0], r0, h + 2.0),
    ));
    let v0 = volume(&s);
    let e = circle(&s, [0.0, 0.0, h], r0);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(d)).unwrap();
    let removed = TAU * (r0 + d / 3.0) * d * d / 2.0;
    close(valid(&r), v0 - removed, CURVED);
    let f = r
        .faces
        .iter()
        .position(|f| matches!(f, ChamferFace::Chamfer { .. }))
        .unwrap();
    assert!(matches!(r.solid.faces[f].surface, Surface::Cone(_)));
}

#[test]
fn rim_of_a_boss_and_its_foot() {
    let (rb, d) = (3.0, 0.8);
    let s = solid_of(unite(
        &bx([-10.0, -10.0, 0.0], [20.0, 20.0, 2.0]),
        &cyl([0.0, 0.0, 2.0], rb, 5.0),
    ));
    let v0 = volume(&s);
    let top = circle(&s, [0.0, 0.0, 7.0], rb);
    let r = chamfer(&s, &[top], &ChamferSpec::symmetric(d)).unwrap();
    close(valid(&r), v0 - TAU * (rb - d / 3.0) * d * d / 2.0, CURVED);
    // The foot is concave: material is added.
    let foot = circle(&s, [0.0, 0.0, 2.0], rb);
    let r = chamfer(&s, &[foot], &ChamferSpec::symmetric(d)).unwrap();
    close(valid(&r), v0 + TAU * (rb + d / 3.0) * d * d / 2.0, CURVED);
    // Both at once, asymmetric with the angle.
    let spec = ChamferSpec::lengths(0.5, 1.0);
    let r = chamfer(&s, &[top, foot], &spec).unwrap();
    valid(&r);
    assert_eq!(chamfers(&r), 2);
}

#[test]
fn top_of_a_cone() {
    let (r0, r1, h, d) = (4.0, 2.0, 5.0, 0.7);
    let s = make_cone(&at(0.0, 0.0, 0.0), r0, r1, h).unwrap();
    let v0 = volume(&s);
    let e = circle(&s, [0.0, 0.0, h], r1);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(d)).unwrap();
    let len = ((r0 - r1).powi(2) + h * h).sqrt();
    let tri = 0.5 * d * d * h / len;
    let rc = (r1 + (r1 - d) + (r1 + d * (r0 - r1) / len)) / 3.0;
    close(valid(&r), v0 - TAU * rc * tri, CURVED);
}

#[test]
fn too_large_chamfers_are_refused() {
    let s = bx([0.0; 3], [10.0, 10.0, 2.0]);
    let e = edge(&s, [0.0, 0.0, 2.0], [10.0, 0.0, 2.0]);
    for d in [2.0, 2.5, 6.0] {
        let r = chamfer(&s, &[e], &ChamferSpec::symmetric(d));
        assert!(
            matches!(r, Err(ChamferError::DoesNotFit { .. })),
            "{d}: {r:?}"
        );
    }
    // Two chamfers on the same thin face overlap.
    let s = bx([0.0; 3], [10.0, 2.0, 6.0]);
    let a = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let b = edge(&s, [0.0, 2.0, 6.0], [10.0, 2.0, 6.0]);
    let r = chamfer(&s, &[a, b], &ChamferSpec::symmetric(1.2));
    assert!(matches!(r, Err(ChamferError::DoesNotFit { .. })), "{r:?}");
    // A boss rim larger than the boss.
    let c = cyl([0.0; 3], 1.0, 5.0);
    let e = circle(&c, [0.0, 0.0, 5.0], 1.0);
    let r = chamfer(&c, &[e], &ChamferSpec::symmetric(1.5));
    assert!(matches!(r, Err(ChamferError::DoesNotFit { .. })), "{r:?}");
}

#[test]
fn bad_requests_are_errors() {
    let s = bx([0.0; 3], [10.0, 10.0, 2.0]);
    let e = edge(&s, [0.0, 0.0, 2.0], [10.0, 0.0, 2.0]);
    assert_eq!(
        chamfer(&s, &[], &ChamferSpec::symmetric(1.0)),
        Err(ChamferError::NoEdges)
    );
    assert_eq!(
        chamfer(&s, &[99], &ChamferSpec::symmetric(1.0)),
        Err(ChamferError::UnknownEdge(99))
    );
    for spec in [
        ChamferSpec::symmetric(0.0),
        ChamferSpec::symmetric(-1.0),
        ChamferSpec::symmetric(f64::NAN),
        ChamferSpec::length_angle(1.0, 0.0),
        ChamferSpec::length_angle(1.0, PI),
    ] {
        assert!(matches!(
            chamfer(&s, &[e], &spec),
            Err(ChamferError::BadValue(_))
        ));
    }
}

#[test]
fn unsupported_edges_name_their_faces() {
    // The seam of a cylinder.
    let c = cyl([0.0; 3], 2.0, 5.0);
    let seam = (0..c.edges.len()).find(|&e| c.edges[e].seam).unwrap();
    let r = chamfer(&c, &[seam], &ChamferSpec::symmetric(0.5));
    assert!(matches!(r, Err(ChamferError::Unsupported { .. })), "{r:?}");
}

#[test]
fn the_oblique_end_of_a_cylinder_is_chamfered_all_around() {
    // The cylinder below the plane z = 5 + y: an ellipse all around.
    let down = DVec3::new(0.0, 1.0, -1.0);
    let mut below = Frame::new(DVec3::new(0.0, 0.0, 5.0), down, DVec3::X).unwrap();
    below.origin -= (below.x + below.y) * 20.0;
    let cut = solid_of(intersect(
        &cyl([0.0; 3], 2.0, 10.0),
        &make_box(&below, 40.0, 40.0, 40.0).unwrap(),
    ));
    let e = (0..cut.edges.len())
        .find(|&e| matches!(cut.edges[e].curve, Curve::Ellipse(_)))
        .expect("the oblique end");
    let r = chamfer(&cut, &[e], &ChamferSpec::symmetric(0.3)).unwrap();
    let v0 = solid_properties(&cut).unwrap().volume;
    let lost = v0 - valid(&r);
    // Half the square of the length times the ellipse's circumference and
    // the sine of the angle between the faces (45 to 135 degrees).
    let around = 15.3 * 0.045;
    assert!(lost > 0.65 * around && lost < 1.02 * around, "{lost}");
}

fn seg(a: (f64, f64), b: (f64, f64)) -> Curve2 {
    Curve2::Line {
        a: DVec2::new(a.0, a.1),
        b: DVec2::new(b.0, b.1),
    }
}

fn arc(c: (f64, f64), s: (f64, f64), e: (f64, f64)) -> Curve2 {
    Curve2::Arc {
        center: DVec2::new(c.0, c.1),
        start: DVec2::new(s.0, s.1),
        end: DVec2::new(e.0, e.1),
    }
}

/// The pad of `curves` (in the XY plane) from 0 to `h`.
fn pad(curves: &[Curve2], h: f64) -> Solid {
    let regs = regions(&find_loops(curves, 1e-9));
    let (s, _) = prism(&Plane::XY, &regs, 0.0, h);
    assert_eq!(check_solid(&s), Ok(()));
    s
}

/// A `w × h` rectangle with corners rounded to `r`.
fn rounded(w: f64, h: f64, r: f64) -> Vec<Curve2> {
    vec![
        seg((r, 0.0), (w - r, 0.0)),
        arc((w - r, r), (w - r, 0.0), (w, r)),
        seg((w, r), (w, h - r)),
        arc((w - r, h - r), (w, h - r), (w - r, h)),
        seg((w - r, h), (r, h)),
        arc((r, h - r), (r, h), (0.0, h - r)),
        seg((0.0, h - r), (0.0, r)),
        arc((r, r), (0.0, r), (r, 0.0)),
    ]
}

#[test]
fn a_tangent_chain_is_chamfered_as_one() {
    let (w, h, r, t, d) = (20.0, 12.0, 3.0, 5.0, 1.0);
    let s = pad(&rounded(w, h, r), t);
    let v0 = volume(&s);
    // One straight edge of the top rim: the whole rim follows.
    let e = edge(&s, [r, 0.0, t], [w - r, 0.0, t]);
    let res = chamfer(&s, &[e], &ChamferSpec::symmetric(d)).unwrap();
    assert_eq!(res.edges.len(), 8);
    let straight = 2.0 * (w - 2.0 * r) + 2.0 * (h - 2.0 * r);
    let removed = straight * d * d / 2.0 + TAU * (r - d / 3.0) * d * d / 2.0;
    close(valid(&res), v0 - removed, CURVED);
    assert_eq!(chamfers(&res), 8);
    assert_eq!(res.solid.faces.len(), s.faces.len() + 8);
    // The concave rim of a rounded pocket.
    let block = bx([-5.0, -5.0, -5.0], [w + 10.0, h + 10.0, 10.0]);
    let pocket = solid_of(subtract(&block, &pad(&rounded(w, h, r), 10.0)));
    let v0 = volume(&pocket);
    let e = edge(&pocket, [r, 0.0, 0.0], [w - r, 0.0, 0.0]);
    let res = chamfer(&pocket, &[e], &ChamferSpec::symmetric(d)).unwrap();
    assert_eq!(res.edges.len(), 8);
    let added = straight * d * d / 2.0 + TAU * (r - d / 3.0) * d * d / 2.0;
    close(valid(&res), v0 + added, CURVED);
}

#[test]
fn a_half_disc_arc_ends_on_planes_through_its_axis() {
    let (rr, t, d) = (5.0, 3.0, 1.0);
    let s = pad(
        &[
            arc((0.0, 0.0), (0.0, -rr), (0.0, rr)),
            seg((0.0, rr), (0.0, -rr)),
        ],
        t,
    );
    let v0 = volume(&s);
    let e = circle(&s, [0.0, 0.0, t], rr);
    let res = chamfer(&s, &[e], &ChamferSpec::symmetric(d)).unwrap();
    close(valid(&res), v0 - PI * (rr - d / 3.0) * d * d / 2.0, CURVED);
    // The arc and the flat meet at a vertex whose third face is curved.
    let flat = (0..s.edges.len())
        .find(|&f| {
            matches!(s.edges[f].curve, Curve::Line(_))
                && s.vertices[s.edges[f].start].z == t
                && s.vertices[s.edges[f].end].z == t
        })
        .unwrap();
    let r = chamfer(&s, &[e, flat], &ChamferSpec::symmetric(d));
    assert!(
        matches!(r, Err(ChamferError::UnsupportedVertex { .. })),
        "{r:?}"
    );
}

#[test]
fn oblique_faces_take_the_angle_into_account() {
    // A prism over a trapezoid: the edge at (10, 0) has a material angle of 60°.
    let (l, a) = (8.0, 60f64.to_radians());
    let x2 = 10.0 - 6.0 / a.tan();
    let s = pad(
        &[
            seg((0.0, 0.0), (10.0, 0.0)),
            seg((10.0, 0.0), (x2, 6.0)),
            seg((x2, 6.0), (0.0, 6.0)),
            seg((0.0, 6.0), (0.0, 0.0)),
        ],
        l,
    );
    let v0 = volume(&s);
    let e = edge(&s, [10.0, 0.0, 0.0], [10.0, 0.0, l]);
    let res = chamfer(&s, &[e], &ChamferSpec::lengths(1.0, 2.0)).unwrap();
    close(valid(&res), v0 - 0.5 * 1.0 * 2.0 * a.sin() * l, PLANAR);
    // Length 1 with 45° to its face: the law of sines gives the other length.
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    let ang = 45f64.to_radians();
    let spec = ChamferSpec::length_angle(1.5, ang).with_reference(front);
    let res = chamfer(&s, &[e], &spec).unwrap();
    let l2 = 1.5 * ang.sin() / (a + ang).sin();
    close(valid(&res), v0 - 0.5 * 1.5 * l2 * a.sin() * l, PLANAR);
}

#[test]
fn a_concave_corner_is_filled_with_a_triangle() {
    let d = 1.0;
    let s = solid_of(subtract(
        &bx([0.0; 3], [10.0, 10.0, 10.0]),
        &bx([5.0; 3], [10.0, 10.0, 10.0]),
    ));
    let v0 = volume(&s);
    let p = [5.0, 5.0, 5.0];
    let edges = [
        edge(&s, p, [10.0, 5.0, 5.0]),
        edge(&s, p, [5.0, 10.0, 5.0]),
        edge(&s, p, [5.0, 5.0, 10.0]),
    ];
    let r = chamfer(&s, &edges, &ChamferSpec::symmetric(d)).unwrap();
    close(
        valid(&r),
        v0 + d * d * 15.0 / 2.0 - 2.0 * d * d * d / 3.0,
        PLANAR,
    );
    assert_eq!(corners(&r), 1);
}

#[test]
fn a_chamfered_solid_goes_on_through_booleans_and_chamfers() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(2.0)).unwrap();
    // A second chamfer on the result, on the opposite edge.
    let e2 = edge(&r.solid, [0.0, 8.0, 6.0], [10.0, 8.0, 6.0]);
    let r2 = chamfer(&r.solid, &[e2], &ChamferSpec::symmetric(1.0)).unwrap();
    close(valid(&r2), 480.0 - 20.0 - 5.0, PLANAR);
    // A hole through the chamfer face and a box across the edge.
    let holed = subtract(&r2.solid, &cyl([5.0, 1.0, -1.0], 0.5, 10.0)).unwrap();
    let holed = holed.solid().unwrap();
    assert_eq!(check_solid_deep(holed), Ok(()));
    assert_watertight(&tessellate_with(holed, 64));
    let cut = solid_of(subtract(holed, &bx([4.0, -1.0, 4.0], [2.0, 4.0, 4.0])));
    assert_eq!(check_solid_deep(&cut), Ok(()));
    assert_watertight(&tessellate_with(&cut, 64));
    let joined = solid_of(unite(&cut, &bx([9.0, 2.0, 2.0], [3.0, 3.0, 3.0])));
    assert_eq!(check_solid_deep(&joined), Ok(()));
    // The chamfer of a hole rim, then a boolean through the cone.
    let plate = solid_of(subtract(
        &bx([-10.0, -10.0, 0.0], [20.0, 20.0, 4.0]),
        &cyl([0.0, 0.0, -1.0], 3.0, 6.0),
    ));
    let rim = circle(&plate, [0.0, 0.0, 4.0], 3.0);
    let r = chamfer(&plate, &[rim], &ChamferSpec::symmetric(1.0)).unwrap();
    let cut = solid_of(subtract(
        &r.solid,
        &bx([0.0, -20.0, -1.0], [20.0, 40.0, 10.0]),
    ));
    assert_eq!(check_solid_deep(&cut), Ok(()));
    assert_watertight(&tessellate_with(&cut, 64));
}

#[test]
fn length_sweep_on_a_plate_edge() {
    // The front face is 2 high: lengths below fit, from 2 on they do not.
    let s = bx([0.0; 3], [10.0, 10.0, 2.0]);
    let e = edge(&s, [0.0, 0.0, 2.0], [10.0, 0.0, 2.0]);
    let mut d = 1e-3;
    while d < 4.0 {
        let r = chamfer(&s, &[e], &ChamferSpec::symmetric(d));
        if d < 2.0 - 1e-3 {
            let r = r.unwrap_or_else(|err| panic!("{d}: {err}"));
            close(valid(&r), 200.0 - d * d / 2.0 * 10.0, PLANAR);
        } else if d > 2.0 + 1e-3 {
            assert!(
                matches!(r, Err(ChamferError::DoesNotFit { .. })),
                "{d}: {r:?}"
            );
        }
        d *= 1.7;
    }
    // Lengths close to the face height on both sides.
    for d in [2.0 - 1e-4, 2.0 - 1e-6, 2.0, 2.0 + 1e-6, 2.0 + 1e-4] {
        match chamfer(&s, &[e], &ChamferSpec::symmetric(d)) {
            Ok(r) => {
                assert!(d < 2.0, "{d}");
                close(valid(&r), 200.0 - d * d / 2.0 * 10.0, PLANAR);
            }
            Err(err) => assert!(d >= 2.0 - 1e-5, "{d}: {err}"),
        }
    }
}

#[test]
fn random_boxes_with_every_edge_chamfered() {
    let mut rng = Lcg(7);
    for case in 0..12 {
        let f = random_frame(&mut rng);
        let (a, b, c) = (
            rng.range(4.0, 12.0),
            rng.range(4.0, 12.0),
            rng.range(4.0, 12.0),
        );
        let s = make_box(&f, a, b, c).unwrap();
        let min = a.min(b).min(c);
        // Up to past half the smallest side: two chamfers then overlap.
        let d = rng.range(0.05, 0.7) * min;
        let all: Vec<EdgeId> = (0..s.edges.len()).collect();
        let r = chamfer(&s, &all, &ChamferSpec::symmetric(d));
        if d < 0.5 * min - 1e-6 {
            let r = r.unwrap_or_else(|e| panic!("case {case}: {e}"));
            let expected = a * b * c - 2.0 * d * d * (a + b + c) + 16.0 * d * d * d / 3.0;
            close(valid(&r), expected, 1e-8);
            assert_eq!(r.solid.faces.len(), 26);
        } else {
            assert!(
                matches!(r, Err(ChamferError::DoesNotFit { .. })),
                "case {case} d {d} min {min}: {r:?}"
            );
        }
    }
}

#[test]
fn random_single_edges_with_two_lengths() {
    let mut rng = Lcg(11);
    for case in 0..20 {
        let f = random_frame(&mut rng);
        let (a, b, c) = (
            rng.range(4.0, 12.0),
            rng.range(4.0, 12.0),
            rng.range(4.0, 12.0),
        );
        let s = make_box(&f, a, b, c).unwrap();
        let e = rng.range(0.0, 12.0) as usize;
        let edge = &s.edges[e];
        let len = (s.vertices[edge.end] - s.vertices[edge.start]).length();
        let (l1, l2) = (rng.range(0.1, 6.0), rng.range(0.1, 6.0));
        let r = chamfer(&s, &[e], &ChamferSpec::lengths(l1, l2));
        // The two faces' widths across the edge.
        let mut widths: Vec<f64> = [a, b, c]
            .into_iter()
            .filter(|w| (w - len).abs() > 1e-9)
            .collect();
        if widths.len() == 1 {
            widths.push(widths[0]);
        }
        match r {
            Ok(r) => {
                close(valid(&r), a * b * c - l1 * l2 / 2.0 * len, 1e-8);
            }
            Err(ChamferError::DoesNotFit { .. }) => {
                let fits = |x: f64, y: f64| x < widths[0] && y < widths[1];
                assert!(!fits(l1, l2) || !fits(l2, l1), "case {case}");
            }
            Err(other) => panic!("case {case}: {other}"),
        }
    }
}

/// Area between a chord of angle `phi` and its arc, radius `r`.
fn segment(r: f64, phi: f64) -> f64 {
    r * r / 2.0 * (phi - phi.sin())
}

#[test]
fn straight_edges_along_a_cylinder() {
    let (rr, t) = (5.0, 3.0);
    // A half disc: the edge where the flat meets the cylinder; the cylinder
    // bulges away from the material removed.
    let s = pad(
        &[
            arc((0.0, 0.0), (0.0, -rr), (0.0, rr)),
            seg((0.0, rr), (0.0, -rr)),
        ],
        t,
    );
    let v0 = volume(&s);
    let e = edge(&s, [0.0, rr, 0.0], [0.0, rr, t]);
    for l in [0.3, 1.0, 2.5] {
        let r = chamfer(&s, &[e], &ChamferSpec::symmetric(l)).unwrap();
        let phi = 2.0 * (l / (2.0 * rr)).asin();
        let removed = t * (0.5 * l * rr * phi.sin() + segment(rr, phi));
        close(valid(&r), v0 - removed, CURVED);
        let f = r
            .faces
            .iter()
            .position(|f| matches!(f, ChamferFace::Chamfer { .. }))
            .unwrap();
        assert!(matches!(r.solid.faces[f].surface, Surface::Plane(_)));
    }
    // The angle from the flat.
    let flat = plane_face(&s, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    let spec = ChamferSpec::length_angle(1.0, 45f64.to_radians()).with_reference(flat);
    valid(&chamfer(&s, &[e], &spec).unwrap());
    // A chord longer than the diameter.
    let r = chamfer(&s, &[e], &ChamferSpec::lengths(1.0, 10.5));
    assert!(matches!(r, Err(ChamferError::DoesNotFit { .. })), "{r:?}");

    // A half-round notch in the side of a block: the cylinder bulges into
    // the material removed.
    let rn = 3.0;
    let s = solid_of(subtract(
        &bx([0.0; 3], [10.0, 10.0, 5.0]),
        &cyl([0.0, 5.0, -1.0], rn, 7.0),
    ));
    let v0 = volume(&s);
    let e = edge(&s, [0.0, 5.0 + rn, 0.0], [0.0, 5.0 + rn, 5.0]);
    for l in [0.3, 1.0, 1.5] {
        let r = chamfer(&s, &[e], &ChamferSpec::symmetric(l)).unwrap();
        let phi = 2.0 * (l / (2.0 * rn)).asin();
        let removed = 5.0 * (0.5 * l * rn * phi.sin() - segment(rn, phi));
        close(valid(&r), v0 - removed, CURVED);
    }
}

/// The solid of revolution of the closed profile `curves` (in the XZ plane,
/// x ≥ 0) about the Z axis.
fn turned(curves: &[Curve2]) -> Solid {
    let regs = regions(&find_loops(curves, 1e-9));
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let (s, _) = revolve(&plane, &regs, DVec2::ZERO, DVec2::Y, TAU).unwrap();
    assert_eq!(check_solid(&s), Ok(()));
    s
}

fn poly2(pts: &[(f64, f64)]) -> Vec<Curve2> {
    (0..pts.len())
        .map(|i| seg(pts[i], pts[(i + 1) % pts.len()]))
        .collect()
}

/// The volume swept about the Z axis by the section triangle of a circular
/// chamfer: edge point `o`, lengths `l1`, `l2` along the unit meridian
/// directions `u1`, `u2` into the faces, all in `(r, z)` (Pappus).
pub(super) fn ring(o: (f64, f64), u1: (f64, f64), l1: f64, u2: (f64, f64), l2: f64) -> f64 {
    let n = |u: (f64, f64)| {
        let k = (u.0 * u.0 + u.1 * u.1).sqrt();
        (u.0 / k, u.1 / k)
    };
    let (u1, u2) = (n(u1), n(u2));
    let a = (o.0 + l1 * u1.0, o.1 + l1 * u1.1);
    let b = (o.0 + l2 * u2.0, o.1 + l2 * u2.1);
    let area = 0.5 * ((a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)).abs();
    TAU * (o.0 + a.0 + b.0) / 3.0 * area
}

/// The chamfer face of the result (the only one).
fn chamfer_surface(r: &Chamfered) -> Surface {
    let f = r
        .faces
        .iter()
        .position(|f| matches!(f, ChamferFace::Chamfer { .. }))
        .unwrap();
    r.solid.faces[f].surface.clone()
}

#[test]
fn circular_edges_between_cones_and_cylinders() {
    // A cylinder r 3 up to z 4, a cone up to r 1.5 at z 6, a flat top.
    let s = turned(&poly2(&[
        (0.0, 0.0),
        (3.0, 0.0),
        (3.0, 4.0),
        (1.5, 6.0),
        (0.0, 6.0),
    ]));
    let v0 = volume(&s);
    let cone_up = (-1.5, 2.0);
    // Cylinder / cone, convex at 180° − 36.87°.
    let e = circle(&s, [0.0, 0.0, 4.0], 3.0);
    for (l1, l2) in [(0.5, 0.5), (0.4, 0.9), (1.2, 0.3)] {
        let r = chamfer(&s, &[e], &ChamferSpec::lengths(l1, l2)).unwrap();
        let removed = ring((3.0, 4.0), (0.0, -1.0), l1, cone_up, l2);
        let removed2 = ring((3.0, 4.0), (0.0, -1.0), l2, cone_up, l1);
        let v = valid(&r);
        assert!(
            (v - (v0 - removed)).abs() <= CURVED * v0 || (v - (v0 - removed2)).abs() <= CURVED * v0,
            "{l1} {l2}: {v} vs {} or {}",
            v0 - removed,
            v0 - removed2
        );
        assert_eq!(r.solid.faces.len(), 5);
        assert!(matches!(chamfer_surface(&r), Surface::Cone(_)));
    }
    // With the reference on the cone and an angle: the law of sines.
    let cone = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cone(_)))
        .unwrap();
    let psi = PI - (1.5f64).atan2(2.0);
    let a = 20f64.to_radians();
    let spec = ChamferSpec::length_angle(0.8, a).with_reference(cone);
    let r = chamfer(&s, &[e], &spec).unwrap();
    let l2 = 0.8 * a.sin() / (psi + a).sin();
    close(
        valid(&r),
        v0 - ring((3.0, 4.0), cone_up, 0.8, (0.0, -1.0), l2),
        CURVED,
    );
    // Cone / plane at the top.
    let e = circle(&s, [0.0, 0.0, 6.0], 1.5);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(0.5)).unwrap();
    close(
        valid(&r),
        v0 - ring((1.5, 6.0), (1.5, -2.0), 0.5, (-1.0, 0.0), 0.5),
        CURVED,
    );
    assert!(matches!(chamfer_surface(&r), Surface::Cone(_)));
    // Both at once.
    let both = [e, circle(&s, [0.0, 0.0, 4.0], 3.0)];
    let r = chamfer(&s, &both, &ChamferSpec::symmetric(0.5)).unwrap();
    close(
        valid(&r),
        v0 - ring((1.5, 6.0), (1.5, -2.0), 0.5, (-1.0, 0.0), 0.5)
            - ring((3.0, 4.0), (0.0, -1.0), 0.5, cone_up, 0.5),
        CURVED,
    );
    assert_eq!(chamfers(&r), 2);
}

#[test]
fn a_countersunk_hole() {
    // A plate 4 thick with a bore r 2 and a 45° countersink to r 4 at the top.
    let hole = turned(&poly2(&[
        (0.0, -1.0),
        (2.0, -1.0),
        (2.0, 2.0),
        (4.5, 4.5),
        (0.0, 4.5),
    ]));
    let p = solid_of(subtract(&bx([-8.0, -8.0, 0.0], [16.0, 16.0, 4.0]), &hole));
    let v0 = volume(&p);
    // The rim: plane / cone, convex at 135°.
    let rim = circle(&p, [0.0, 0.0, 4.0], 4.0);
    let r = chamfer(&p, &[rim], &ChamferSpec::symmetric(0.6)).unwrap();
    close(
        valid(&r),
        v0 - ring((4.0, 4.0), (1.0, 0.0), 0.6, (-1.0, -1.0), 0.6),
        CURVED,
    );
    assert!(matches!(chamfer_surface(&r), Surface::Cone(_)));
    // Countersink / bore: cone / coaxial cylinder, convex at 135°.
    let foot = circle(&p, [0.0, 0.0, 2.0], 2.0);
    let r = chamfer(&p, &[foot], &ChamferSpec::lengths(0.5, 0.7)).unwrap();
    let v = valid(&r);
    let a = v0 - ring((2.0, 2.0), (1.0, 1.0), 0.5, (0.0, -1.0), 0.7);
    let b = v0 - ring((2.0, 2.0), (1.0, 1.0), 0.7, (0.0, -1.0), 0.5);
    assert!((v - a).abs() <= CURVED * v0 || (v - b).abs() <= CURVED * v0);
    assert!(matches!(chamfer_surface(&r), Surface::Cone(_)));
    // A chamfer longer than the countersink is refused.
    let r = chamfer(&p, &[rim], &ChamferSpec::symmetric(3.0));
    assert!(matches!(r, Err(ChamferError::DoesNotFit { .. })), "{r:?}");
}

/// Simpson's rule for `f` on `[a, b]` with `n` (even) intervals.
fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut s = f(a) + f(b);
    for i in 1..n {
        s += f(a + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    s * h / 3.0
}

#[test]
fn a_straight_edge_ending_on_a_cylinder() {
    // The flat top edge of a half disc ends on the round side at both ends.
    let (rr, t) = (5.0, 3.0);
    let s = pad(
        &[
            arc((0.0, 0.0), (0.0, -rr), (0.0, rr)),
            seg((0.0, rr), (0.0, -rr)),
        ],
        t,
    );
    let v0 = volume(&s);
    let e = edge(&s, [0.0, -rr, t], [0.0, rr, t]);
    let top = plane_face(&s, [0.0, 0.0, t], [0.0, 0.0, 1.0]);
    // Length `a` on the top (across x), `b` down the flat: the section
    // triangle clipped by the disc, `w = √(r² − y²)` wide.
    let removed = |a: f64, b: f64| {
        let y0 = (rr * rr - a * a).sqrt();
        let i1 = rr * rr / 2.0 * (PI / 2.0 - (y0 / rr).asin()) - y0 * a / 2.0;
        let i2 = rr * rr * (rr - y0) - (rr.powi(3) - y0.powi(3)) / 3.0;
        a * b * y0 + 2.0 * b * (i1 - i2 / (2.0 * a))
    };
    for (a, b) in [(0.5, 0.5), (1.5, 1.5), (1.0, 2.0), (2.0, 0.7)] {
        let spec = ChamferSpec::lengths(a, b).with_reference(top);
        let r = chamfer(&s, &[e], &spec).unwrap_or_else(|err| panic!("{a} {b}: {err}"));
        close(v0 - valid(&r), removed(a, b), 1e-3);
        // Top, flat and the round side are trimmed, the bottom is not.
        assert_eq!(r.solid.faces.len(), 5);
        assert_eq!(chamfers(&r), 1);
        let round = (0..s.faces.len())
            .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
            .unwrap();
        assert!(r.faces.contains(&ChamferFace::Input {
            face: round,
            modified: true
        }));
    }
    // Lengths past the disc's height are refused.
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(3.5));
    assert!(matches!(r, Err(ChamferError::DoesNotFit { .. })), "{r:?}");
}

#[test]
fn a_straight_edge_ending_in_a_hole() {
    // A plate whose front edge is cut by a hole of radius 2 at x = 5: the
    // two pieces of the top front edge end on the hole's wall.
    let (rh, l) = (2.0, 1.0);
    let s = solid_of(subtract(
        &bx([0.0; 3], [10.0, 10.0, 2.0]),
        &cyl([5.0, 0.0, -1.0], rh, 4.0),
    ));
    let v0 = volume(&s);
    let e = edge(&s, [0.0, 0.0, 2.0], [3.0, 0.0, 2.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(l)).unwrap();
    // Along the edge, then into the hole where the wall is `h = 2 sin θ`
    // from the front (x = 5 − 2 cos θ): the part of the triangle beyond it.
    let theta1 = (l / rh).asin();
    let extra = simpson(
        |th: f64| {
            let h = rh * th.sin();
            (l - h).powi(2) / 2.0 * rh * th.sin()
        },
        0.0,
        theta1,
        2000,
    );
    close(v0 - valid(&r), 3.0 * l * l / 2.0 + extra, 1e-3);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 1);
    // Both pieces at once.
    let e2 = edge(&s, [7.0, 0.0, 2.0], [10.0, 0.0, 2.0]);
    let r = chamfer(&s, &[e, e2], &ChamferSpec::symmetric(l)).unwrap();
    close(v0 - valid(&r), 2.0 * (3.0 * l * l / 2.0 + extra), 1e-3);
    assert_eq!(chamfers(&r), 2);
}

#[test]
fn a_rib_top_edge_running_into_a_cylinder_side_stops_on_it() {
    // A rib along a cylinder: its top edge runs into the cylinder's side, and
    // the chamfer ends at the cylinder.
    let s = solid_of(unite(
        &bx([0.0, -1.0, 0.0], [10.0, 2.0, 3.0]),
        &cyl([0.0, 0.0, 0.0], 2.0, 6.0),
    ));
    let e = edge(&s, [10.0, -1.0, 3.0], [(4.0f64 - 1.0).sqrt(), -1.0, 3.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(0.5)).expect("chamfered up to the side");
    // The triangle u + v ≤ 0.5 (u in from y = -1), each point run from the
    // cylinder, x = √(4 − (1 − u)²), to the end face x = 10.
    let removed = simpson(
        |u: f64| (10.0 - (4.0 - (1.0 - u) * (1.0 - u)).sqrt()) * (0.5 - u),
        0.0,
        0.5,
        200,
    );
    valid(&r);
    let exact = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
    let before = exact(&s);
    let got = before - exact(&r.solid);
    assert!((got - removed).abs() <= 1e-8 * before, "{got} vs {removed}");
    assert_eq!(chamfers(&r), 1);
}

/// The L of [`l_shape`] placed in frame `f`, and a map of its points.
fn l_in(f: &Frame) -> (Solid, impl Fn([f64; 3]) -> [f64; 3]) {
    let g = *f;
    let to = move |p: [f64; 3]| (g.origin + g.x * p[0] + g.y * p[1] + g.z * p[2]).to_array();
    let part = |o: [f64; 3], d: [f64; 3]| {
        let fr = Frame {
            origin: DVec3::from(to(o)),
            ..g
        };
        make_box(&fr, d[0], d[1], d[2]).unwrap()
    };
    let s = solid_of(unite(
        &part([0.0; 3], [10.0, 10.0, 2.0]),
        &part([0.0; 3], [2.0, 10.0, 10.0]),
    ));
    (s, to)
}

#[test]
fn a_vertex_of_mixed_convexity() {
    // At (2, 0, 2) of the L the front face has a reflex corner: the top edge
    // of the floor and the side edge of the wall are convex, the edge between
    // floor and wall is concave. With d = 1 the convex chamfers remove
    // ∫ (2 − s)(18 − s) dy, s = 1 + y over y ∈ [0, 1] = 25/3; the concave one
    // adds 5, of which the convex chamfers cut 1/2 + 1/12 again.
    let mut rng = Lcg(5);
    for case in 0..6 {
        let f = if case == 0 {
            Frame::WORLD
        } else {
            random_frame(&mut rng)
        };
        let (s, to) = l_in(&f);
        let v = [2.0, 0.0, 2.0];
        let floor = edge(&s, to(v), to([10.0, 0.0, 2.0]));
        let wall = edge(&s, to(v), to([2.0, 0.0, 10.0]));
        let inner = edge(&s, to(v), to([2.0, 10.0, 2.0]));
        let spec = ChamferSpec::symmetric(1.0);
        let r = chamfer(&s, &[floor, wall], &spec).unwrap_or_else(|e| panic!("{case}: {e}"));
        close(valid(&r), 360.0 - 25.0 / 3.0, 1e-9);
        assert_eq!((r.solid.faces.len(), chamfers(&r)), (10, 2));
        let r = chamfer(&s, &[floor, wall, inner], &spec).unwrap_or_else(|e| panic!("{case}: {e}"));
        close(valid(&r), 365.0 - 25.0 / 3.0 - 7.0 / 12.0, 1e-9);
        assert_eq!((r.solid.faces.len(), chamfers(&r), corners(&r)), (11, 3, 0));
        assert_eq!(r.solid.euler(), 2);
        // The three chamfer planes meet at (2.5, 1.5, 2.5).
        let p = DVec3::from(to([2.5, 1.5, 2.5]));
        assert!(r.solid.vertices.iter().any(|q| (*q - p).length() < 1e-9));
    }
    // Two lengths.
    let s = l_shape();
    let v = [2.0, 0.0, 2.0];
    let es = [
        edge(&s, v, [10.0, 0.0, 2.0]),
        edge(&s, v, [2.0, 0.0, 10.0]),
        edge(&s, v, [2.0, 10.0, 2.0]),
    ];
    let r = chamfer(&s, &es, &ChamferSpec::lengths(0.6, 1.3)).unwrap();
    valid(&r);
    assert_eq!(chamfers(&r), 3);
    // One convex edge with the concave one is not supported.
    let r = chamfer(&s, &[es[0], es[2]], &ChamferSpec::symmetric(1.0));
    assert!(
        matches!(r, Err(ChamferError::UnsupportedVertex { .. })),
        "{r:?}"
    );
}

/// The volume swept about the Z axis by the triangle `o a b` in `(r, z)`.
fn tri_ring(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let area = 0.5 * ((a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)).abs();
    TAU * (o.0 + a.0 + b.0) / 3.0 * area
}

/// The volume swept about the Z axis by the circular segment between the
/// arc of the circle (`c`, `r` in `(r, z)`) from angle `a0` to `a1` and its
/// chord.
fn segment_ring(c: (f64, f64), r: f64, a0: f64, a1: f64) -> f64 {
    let phi = (a1 - a0).abs();
    let area = segment(r, phi);
    let d = 4.0 * r * (phi / 2.0).sin().powi(3) / (3.0 * (phi - phi.sin()));
    TAU * (c.0 + d * ((a0 + a1) / 2.0).cos()) * area
}

/// The point at angle `a` on the circle `c`, `r`.
fn on(c: (f64, f64), r: f64, a: f64) -> (f64, f64) {
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

#[test]
fn circles_on_spheres_and_tori() {
    // A hemisphere r 3 on its flat face: the equator, plane / sphere at 90°.
    let rs = 3.0;
    let hemi = turned(&[
        arc((0.0, 0.0), (rs, 0.0), (0.0, rs)),
        seg((0.0, rs), (0.0, 0.0)),
        seg((0.0, 0.0), (rs, 0.0)),
    ]);
    let v0 = volume(&hemi);
    let e = circle(&hemi, [0.0; 3], rs);
    for l in [0.3, 1.0, 2.0] {
        let r = chamfer(&hemi, &[e], &ChamferSpec::symmetric(l)).unwrap();
        let phi = 2.0 * (l / (2.0 * rs)).asin();
        let removed = tri_ring((rs, 0.0), (rs - l, 0.0), on((0.0, 0.0), rs, phi))
            + segment_ring((0.0, 0.0), rs, 0.0, phi);
        close(v0 - valid(&r), removed, 1e-3);
        assert_eq!(r.solid.faces.len(), 3);
        assert!(matches!(chamfer_surface(&r), Surface::Cone(_)));
    }
    // The same in random frames: a sphere cut by a box.
    let mut rng = Lcg(3);
    for case in 0..3 {
        let f = random_frame(&mut rng);
        let corner = Frame {
            origin: f.origin - f.x * 5.0 - f.y * 5.0,
            ..f
        };
        let s = solid_of(intersect(
            &make_sphere(&f, rs).unwrap(),
            &make_box(&corner, 10.0, 10.0, 5.0).unwrap(),
        ));
        let e = (0..s.edges.len())
            .find(|&e| matches!(s.edges[e].curve, Curve::Circle(c) if (c.radius - rs).abs() < 1e-9 && !s.edges[e].seam))
            .unwrap();
        let r = chamfer(&s, &[e], &ChamferSpec::symmetric(1.0))
            .unwrap_or_else(|err| panic!("{case}: {err}"));
        let phi = 2.0 * (1.0 / (2.0 * rs)).asin();
        let removed = tri_ring((rs, 0.0), (rs - 1.0, 0.0), on((0.0, 0.0), rs, phi))
            + segment_ring((0.0, 0.0), rs, 0.0, phi);
        close(volume(&s) - valid(&r), removed, 1e-3);
    }
    // Length and angle from the flat face.
    let flat = (0..hemi.faces.len())
        .find(|&f| hemi.faces[f].plane().is_some())
        .unwrap();
    let (l, a) = (1.0, 30f64.to_radians());
    let spec = ChamferSpec::length_angle(l, a).with_reference(flat);
    let r = chamfer(&hemi, &[e], &spec).unwrap();
    // From (rs − l, 0) at the angle `a` to the flat until the sphere.
    let (qa, d) = ((rs - l, 0.0), (a.cos(), a.sin()));
    let b = qa.0 * d.0 + qa.1 * d.1;
    let s = -b + (b * b - (qa.0 * qa.0 - rs * rs)).sqrt();
    let qb = (qa.0 + s * d.0, qa.1 + s * d.1);
    let removed = tri_ring((rs, 0.0), qa, qb) + segment_ring((0.0, 0.0), rs, 0.0, qb.1.atan2(qb.0));
    close(v0 - valid(&r), removed, 1e-3);
    // Length 1 on the sphere with an angle is refused.
    let round = 1 - flat;
    let spec = ChamferSpec::length_angle(l, a).with_reference(round);
    assert!(matches!(
        chamfer(&hemi, &[e], &spec),
        Err(ChamferError::Unsupported { .. })
    ));

    // The foot of a ball r 3 sunk 1 into a block: concave, material added
    // between the chamfer cone and the sphere bulging into it.
    let ball = solid_of(unite(
        &bx([-6.0, -6.0, -3.0], [12.0, 12.0, 3.0]),
        &make_sphere(&at(0.0, 0.0, 1.0), rs).unwrap(),
    ));
    let v0 = volume(&ball);
    let rf = 8f64.sqrt();
    let e = circle(&ball, [0.0; 3], rf);
    let l = 0.8;
    let r = chamfer(&ball, &[e], &ChamferSpec::symmetric(l)).unwrap();
    let a0 = (-1.0f64).atan2(rf);
    let phi = 2.0 * (l / (2.0 * rs)).asin();
    let added = tri_ring((rf, 0.0), (rf + l, 0.0), on((0.0, 1.0), rs, a0 + phi))
        - segment_ring((0.0, 1.0), rs, a0, a0 + phi);
    close(valid(&r) - v0, added, 1e-3);

    // The lower half of a torus (major 5, minor 2): its outer and inner rims
    // on the flat face, plane / torus at 90°.
    let (big, small) = (5.0, 2.0);
    let half = turned(&[
        arc((big, 0.0), (big + small, 0.0), (big - small, 0.0)),
        seg((big - small, 0.0), (big + small, 0.0)),
    ]);
    let v0 = volume(&half);
    let outer = circle(&half, [0.0; 3], big + small);
    let inner = circle(&half, [0.0; 3], big - small);
    let l = 0.7;
    let phi = 2.0 * (l / (2.0 * small)).asin();
    let c = (big, 0.0);
    let cut_outer = tri_ring(
        (big + small, 0.0),
        (big + small - l, 0.0),
        on(c, small, phi),
    ) + segment_ring(c, small, 0.0, phi);
    let cut_inner = tri_ring(
        (big - small, 0.0),
        (big - small + l, 0.0),
        on(c, small, PI - phi),
    ) + segment_ring(c, small, PI - phi, PI);
    let r = chamfer(&half, &[outer], &ChamferSpec::symmetric(l)).unwrap();
    close(v0 - valid(&r), cut_outer, 1e-3);
    let r = chamfer(&half, &[inner], &ChamferSpec::symmetric(l)).unwrap();
    close(v0 - valid(&r), cut_inner, 1e-3);
    let r = chamfer(&half, &[outer, inner], &ChamferSpec::symmetric(l)).unwrap();
    close(v0 - valid(&r), cut_outer + cut_inner, 1e-3);
    assert_eq!((r.solid.faces.len(), chamfers(&r)), (4, 2));
    // A chord wider than the tube is refused.
    let r = chamfer(&half, &[outer], &ChamferSpec::lengths(0.5, 4.5));
    assert!(matches!(r, Err(ChamferError::DoesNotFit { .. })), "{r:?}");
}

fn ends(r: &Chamfered) -> usize {
    count(r, |f| matches!(f, ChamferFace::End { .. }))
}

/// The arc edge on the circle of `radius` about `center` with an end at `p`.
fn circle_arc(s: &Solid, center: [f64; 3], radius: f64, p: [f64; 3]) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| {
            let edge = &s.edges[e];
            match edge.curve {
                Curve::Circle(c) => {
                    (c.center - v3(center)).length() < 1e-6
                        && (c.radius - radius).abs() < 1e-6
                        && [edge.start, edge.end]
                            .iter()
                            .any(|&v| (s.vertices[v] - v3(p)).length() < 1e-6)
                }
                _ => false,
            }
        })
        .expect("no such arc")
}

/// The vertices of `s`, rounded to 1e-6 and sorted.
fn points(s: &Solid) -> Vec<[i64; 3]> {
    let mut v: Vec<[i64; 3]> = s
        .vertices
        .iter()
        .map(|p| [0, 1, 2].map(|k| (p[k] * 1e6).round() as i64))
        .collect();
    v.sort_unstable();
    v
}

fn has_vertex(r: &Chamfered, p: [f64; 3]) -> bool {
    r.solid
        .vertices
        .iter()
        .any(|v| (*v - v3(p)).length() < 1e-9)
}

#[test]
fn minimal_propagation_on_a_block_changes_nothing() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let f = edge(&s, [10.0, 0.0, 6.0], [10.0, 8.0, 6.0]);
    for spec in [ChamferSpec::symmetric(1.5), ChamferSpec::lengths(2.0, 0.5)] {
        let tangency = chamfer(&s, &[e, f], &spec).unwrap();
        let minimal = chamfer(&s, &[e, f], &spec.with_propagation(Propagation::Minimal)).unwrap();
        close(valid(&minimal), valid(&tangency), PLANAR);
        assert_eq!(minimal.edges, vec![e, f]);
        assert_eq!(minimal.faces, tangency.faces);
        assert_eq!(ends(&minimal), 0);
    }
}

#[test]
fn minimal_propagation_stops_a_tangent_chain_with_step_faces() {
    let (w, h, r, t, d) = (20.0, 12.0, 3.0, 5.0, 1.0);
    let s = pad(&rounded(w, h, r), t);
    let v0 = volume(&s);
    let line = edge(&s, [r, 0.0, t], [w - r, 0.0, t]);
    let arc = circle_arc(&s, [w - r, r, t], r, [w - r, 0.0, t]);
    let minimal = ChamferSpec::symmetric(d).with_propagation(Propagation::Minimal);
    let line_part = (w - 2.0 * r) * d * d / 2.0;
    // A quarter turn of the section triangle (Pappus: centroid at r - d/3).
    let arc_part = PI / 2.0 * (r - d / 3.0) * d * d / 2.0;
    for (edges, removed) in [
        (vec![line], line_part),
        (vec![arc], arc_part),
        (vec![line, arc], line_part + arc_part),
    ] {
        let res = chamfer(&s, &edges, &minimal).unwrap();
        assert_eq!(res.edges, edges);
        close(v0 - valid(&res), removed, CURVED);
        assert_eq!(chamfers(&res), edges.len());
        // A step face at each open end of the selection: a plane
        // perpendicular to the edge through its end vertex.
        assert_eq!(ends(&res), 2);
        assert_eq!(res.solid.faces.len(), s.faces.len() + edges.len() + 2);
        for (k, f) in res.faces.iter().enumerate() {
            if let ChamferFace::End { edge, vertex } = f {
                assert!(edges.contains(edge));
                let pl = res.solid.faces[k].plane().expect("a planar step face");
                let dir = out_dir(&s, *edge, *vertex);
                assert!(pl.normal().cross(dir).length() < 1e-9);
                assert!(pl.normal().dot(s.vertices[*vertex] - pl.origin).abs() < 1e-9);
            }
        }
    }
    // Every edge of the rim given: the same as tangency propagation.
    let all = chamfer(&s, &[line], &ChamferSpec::symmetric(d)).unwrap();
    let res = chamfer(&s, &all.edges, &minimal).unwrap();
    close(valid(&res), valid(&all), CURVED);
    assert_eq!((res.edges.len(), ends(&res)), (8, 0));
    // The concave rim of a rounded pocket: material added up to the steps.
    let block = bx([-5.0, -5.0, -5.0], [w + 10.0, h + 10.0, 10.0]);
    let pocket = solid_of(subtract(&block, &pad(&rounded(w, h, r), 10.0)));
    let p0 = volume(&pocket);
    let e = edge(&pocket, [r, 0.0, 0.0], [w - r, 0.0, 0.0]);
    let res = chamfer(&pocket, &[e], &minimal).unwrap();
    assert_eq!(res.edges, vec![e]);
    close(valid(&res) - p0, line_part, CURVED);
    assert_eq!(ends(&res), 2);
    // A pad chamfered with steps takes a second chamfer.
    let first = chamfer(&s, &[line], &minimal).unwrap();
    let next = edge(&first.solid, [0.0, r, t], [0.0, h - r, t]);
    let again = chamfer(&first.solid, &[next], &minimal).unwrap();
    close(
        v0 - valid(&again),
        line_part + (h - 2.0 * r) * d * d / 2.0,
        CURVED,
    );
    assert_eq!(ends(&again), 2);
}

#[test]
fn reversed_puts_length_1_on_the_other_face() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let top = plane_face(&s, [0.0, 0.0, 6.0], [0.0, 0.0, 1.0]);
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    // With a reference: Reverse moves length 1 to the other face.
    for (reference, on_top) in [(top, 0.5), (front, 2.0)] {
        let spec = ChamferSpec::lengths(2.0, 0.5)
            .with_reference(reference)
            .with_reversed(true);
        let r = chamfer(&s, &[e], &spec).unwrap();
        close(valid(&r), 480.0 - 2.0 * 0.5 / 2.0 * 10.0, PLANAR);
        assert!(has_vertex(&r, [0.0, on_top, 6.0]));
    }
    // With an angle: length and angle are measured on the other face.
    let a = 30f64.to_radians();
    let spec = ChamferSpec::length_angle(2.0, a)
        .with_reference(top)
        .with_reversed(true);
    let r = chamfer(&s, &[e], &spec).unwrap();
    let l2 = 2.0 * a.tan();
    close(valid(&r), 480.0 - 2.0 * l2 / 2.0 * 10.0, PLANAR);
    assert!(has_vertex(&r, [0.0, l2, 6.0]));
    assert!(has_vertex(&r, [0.0, 0.0, 4.0]));
    // Without a reference every chain flips: two separate edges, each with
    // length 1 on the face opposite the default one.
    let g = edge(&s, [0.0, 8.0, 0.0], [10.0, 8.0, 0.0]);
    let spec = ChamferSpec::lengths(2.0, 0.5);
    let plain = chamfer(&s, &[e, g], &spec).unwrap();
    let flipped = chamfer(&s, &[e, g], &spec.with_reversed(true)).unwrap();
    close(valid(&plain), valid(&flipped), PLANAR);
    for (x, y) in [(&plain, &flipped), (&flipped, &plain)] {
        for (edge_end, inward) in [
            ([0.0, 0.0, 6.0], [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]),
            ([0.0, 8.0, 0.0], [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]),
        ] {
            // Where `x` puts 2 on one face, `y` puts it on the other.
            let at = |r: &Chamfered, k: usize, l: f64| {
                has_vertex(r, (v3(edge_end) + v3(inward[k]) * l).into())
            };
            for k in 0..2 {
                if at(x, k, 2.0) {
                    assert!(at(y, k, 0.5) && at(y, 1 - k, 2.0));
                }
            }
            assert!(at(x, 0, 2.0) || at(x, 1, 2.0));
        }
    }
    assert_ne!(points(&plain.solid), points(&flipped.solid));
    // Equal lengths: Reverse changes nothing.
    let sym = ChamferSpec::symmetric(1.0);
    let a = chamfer(&s, &[e, g], &sym).unwrap();
    let b = chamfer(&s, &[e, g], &sym.with_reversed(true)).unwrap();
    valid(&b);
    assert_eq!(points(&a.solid), points(&b.solid));
}

/// DU5: one chain reversed on its own (the arrow on an edge): the
/// flipped edge's chain swaps its lengths, the other keeps them, and with
/// Reverse on top both swap again.
#[test]
fn a_flipped_edge_reverses_its_chain_alone() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let g = edge(&s, [0.0, 8.0, 0.0], [10.0, 8.0, 0.0]);
    let spec = ChamferSpec::lengths(2.0, 0.5);
    let plain = chamfer(&s, &[e, g], &spec).unwrap();
    let all = chamfer(&s, &[e, g], &spec.with_reversed(true)).unwrap();
    let one = chamfer(&s, &[e, g], &spec.with_flipped(vec![g])).unwrap();
    let both = chamfer(&s, &[e, g], &spec.with_reversed(true).with_flipped(vec![g])).unwrap();
    close(valid(&one), valid(&plain), PLANAR);
    close(valid(&both), valid(&plain), PLANAR);
    // The corner of each chamfer at x = 0: e's and g's, on its first face
    // (top for e, bottom for g).
    let side = |r: &Chamfered, at: [f64; 3], dir: [f64; 3]| {
        if has_vertex(r, (v3(at) + v3(dir) * 2.0).into()) {
            2.0
        } else {
            0.5
        }
    };
    let state = |r: &Chamfered| {
        (
            side(r, [0.0, 0.0, 6.0], [0.0, 1.0, 0.0]),
            side(r, [0.0, 8.0, 0.0], [0.0, -1.0, 0.0]),
        )
    };
    let (pe, pg) = state(&plain);
    assert_eq!(state(&all), (2.5 - pe, 2.5 - pg));
    assert_eq!(state(&one), (pe, 2.5 - pg), "only g's chain swaps");
    assert_eq!(
        state(&both),
        (2.5 - pe, pg),
        "Reverse swaps e, g swaps back"
    );
    // A flipped edge outside the chamfered ones changes nothing.
    let h = edge(&s, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
    let other = chamfer(&s, &[e, g], &spec.with_flipped(vec![h])).unwrap();
    assert_eq!(points(&other.solid), points(&plain.solid));
}

#[test]
fn reversed_on_a_cylinder_rim_and_a_tangent_chain() {
    let (rad, h) = (5.0, 4.0);
    let s = cyl([0.0; 3], rad, h);
    let e = circle(&s, [0.0, 0.0, h], rad);
    // Pappus: the section triangle's centroid lies a third of the top
    // length inside the rim.
    let ring = |on_top: f64, on_side: f64| TAU * (rad - on_top / 3.0) * on_top * on_side / 2.0;
    let v0 = volume(&s);
    let spec = ChamferSpec::lengths(2.0, 0.5);
    let mut got = Vec::new();
    for reversed in [false, true] {
        for propagation in [Propagation::Tangency, Propagation::Minimal] {
            let r = chamfer(
                &s,
                &[e],
                &spec.with_reversed(reversed).with_propagation(propagation),
            )
            .unwrap();
            assert_eq!((r.edges.clone(), ends(&r)), (vec![e], 0));
            got.push(v0 - valid(&r));
        }
    }
    close(got[0], got[1], CURVED);
    close(got[2], got[3], CURVED);
    let (a, b) = (ring(2.0, 0.5), ring(0.5, 2.0));
    let near = |x: f64, y: f64| (x - y).abs() < 1e-4 * y;
    assert!(
        (near(got[0], a) && near(got[2], b)) || (near(got[0], b) && near(got[2], a)),
        "{got:?} vs {a}, {b}"
    );
    // A rounded pad's rim: the side is kept along the chain and flips as
    // one (the arcs remove more when the long length is on the side).
    let (w, hh, r, t) = (20.0, 12.0, 3.0, 5.0);
    let s = pad(&rounded(w, hh, r), t);
    let v0 = volume(&s);
    let e = edge(&s, [r, 0.0, t], [w - r, 0.0, t]);
    let straight = 2.0 * (w - 2.0 * r) + 2.0 * (hh - 2.0 * r);
    let rim = |on_top: f64| (straight + TAU * (r - on_top / 3.0)) * 0.5;
    let (a, b) = (rim(2.0), rim(0.5));
    let plain = v0 - valid(&chamfer(&s, &[e], &spec).unwrap());
    let flipped = v0 - valid(&chamfer(&s, &[e], &spec.with_reversed(true)).unwrap());
    assert!(
        (near(plain, a) && near(flipped, b)) || (near(plain, b) && near(flipped, a)),
        "{plain} {flipped} vs {a}, {b}"
    );
}

/// A flange of radius 65 up to z = 12, a hub of radius 30 up to z = 45 (its
/// seam away from the rib) and a rib 4 thick about the zx plane whose top runs
/// at 45° from the hub at z = 40 down to the flange top at r = 58. Its top edge
/// runs into the hub: the chamfer runs out on the hub, trimmed by its cylinder.
#[test]
fn a_rib_top_edge_running_into_a_hub_is_chamfered_up_to_it() {
    let away = Frame {
        x: -DVec3::X,
        y: -DVec3::Y,
        ..Frame::WORLD
    };
    let hub = make_cylinder(&away, 30.0, 45.0).unwrap();
    let s = solid_of(unite(&cyl([0.0; 3], 65.0, 12.0), &hub));
    // In (z, x), run on into the flange and the hub.
    let profile = [(6.0, 64.0), (44.0, 26.0), (6.0, 26.0)];
    let curves: Vec<_> = (0..3)
        .map(|k| seg(profile[k], profile[(k + 1) % 3]))
        .collect();
    let plane = Plane {
        origin: DVec3::new(0.0, -2.0, 0.0),
        x: DVec3::Z,
        y: DVec3::X,
    };
    let (rib, _) = prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, 4.0);
    let s = solid_of(unite(&s, &rib));
    let x0 = (900.0f64 - 4.0).sqrt();
    let e = edge(&s, [x0, -2.0, 70.0 - x0], [58.0, -2.0, 12.0]);
    let r = chamfer(&s, &[e], &ChamferSpec::symmetric(1.0)).expect("chamfered up to the hub");
    valid(&r);
    assert_eq!(chamfers(&r), 1);
    // The removed triangle u + v ≤ 1 (u from the rib side, v below the
    // top), each point run along the edge from the hub, x = √(900 − (u −
    // 2)²), to the flange top, x = 58 − √2·v, √2 per unit of x.
    let removed = simpson(
        |u| {
            let hub = (900.0 - (u - 2.0) * (u - 2.0)).sqrt();
            2f64.sqrt() * (58.0 - hub) * (1.0 - u) - (1.0 - u) * (1.0 - u)
        },
        0.0,
        1.0,
        200,
    );
    let exact = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
    let (before, after) = (exact(&s), exact(&r.solid));
    // The volumes of the whole part (about 2.5e5) are integrated to a few
    // parts in 1e9: compare at that scale.
    assert!(
        (before - after - removed).abs() <= 1e-8 * before,
        "{} vs {removed}",
        before - after
    );
}
