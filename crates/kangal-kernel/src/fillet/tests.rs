// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet tests (docs/design/fillet.md §6).

use super::*;
use crate::boolean::{subtract, unite};
use crate::check::check_solid_deep;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder};
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use crate::testing::random_frame;
use crate::testing::Lcg;
use std::f64::consts::PI;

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

pub(super) fn solid_of(r: Result<BooleanResult, BooleanError>) -> Solid {
    match r.unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    }
}

pub(super) fn v3(p: [f64; 3]) -> DVec3 {
    DVec3::from(p)
}

/// The edge from `a` to `b` (either direction).
pub(super) fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
    let (a, b) = (v3(a), v3(b));
    let near = |p: DVec3, q: DVec3| (p - q).length() < 1e-6;
    (0..s.edges.len())
        .find(|&e| {
            let (p, q) = (s.vertices[s.edges[e].start], s.vertices[s.edges[e].end]);
            (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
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

pub(super) fn volume(s: &Solid) -> f64 {
    tessellate_with(s, 512).volume()
}

/// [`valid`], and the volume integrated over the faces.
pub(super) fn exact(input: &Solid, r: &Filleted) -> f64 {
    valid(input, r);
    integrated(&r.solid)
}

/// The volume integrated over the faces.
pub(super) fn integrated(s: &Solid) -> f64 {
    crate::measure::solid_properties(s)
        .expect("measurable")
        .volume
}

/// Every property a filleted solid must have: valid (also deeply), one
/// naming entry per face, watertight, and every fillet / corner face tangent
/// to its neighbours along their common edges. Returns the volume.
pub(super) fn valid(input: &Solid, r: &Filleted) -> f64 {
    valid_with(input, r, true)
}

/// [`valid`]; `chains` says whether fillet faces meeting each other must be
/// tangent (not at a mitre).
pub(super) fn valid_with(input: &Solid, r: &Filleted, chains: bool) -> f64 {
    valid_within(input, r, chains, 1e-9)
}

/// [`valid_with`], the normals of tangent faces having a cosine of at least
/// `1 - slack`.
pub(super) fn valid_within(input: &Solid, r: &Filleted, chains: bool, slack: f64) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    let mesh = tessellate_with(s, 128);
    assert_watertight(&mesh);
    assert_tangent(input, r, chains, slack);
    volume(s)
}

/// Along every edge between a fillet face and a face of its input edge,
/// between two fillet faces and between a corner face and any face, the two
/// outward normals agree (G1), checked at five points of the edge. (A
/// fillet face meets the end faces of its edge at an angle.)
fn assert_tangent(input: &Solid, r: &Filleted, chains: bool, slack: f64) {
    let s = &r.solid;
    let expect = |a: &FilletFace, b: &FilletFace| match (a, b) {
        (FilletFace::Corner { .. }, _) | (_, FilletFace::Corner { .. }) => true,
        (FilletFace::Fillet { .. }, FilletFace::Fillet { .. }) => chains,
        (FilletFace::Fillet { edge, merged }, FilletFace::Input { face, .. })
        | (FilletFace::Input { face, .. }, FilletFace::Fillet { edge, merged }) => {
            std::iter::once(edge)
                .chain(merged)
                .any(|&e| input.edge_faces(e).contains(face))
        }
        _ => false,
    };
    for (e, edge) in s.edges.iter().enumerate() {
        if edge.seam {
            continue;
        }
        let fs = s.edge_faces(e);
        assert_eq!(fs.len(), 2, "edge {e}");
        if !expect(&r.faces[fs[0]], &r.faces[fs[1]]) {
            continue;
        }
        for k in 1..6 {
            let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / 6.0;
            let p = edge.curve.eval(t);
            let n = |f: FaceId| {
                let face = &s.faces[f];
                face.normal(face.surface.project(p))
            };
            let (a, b) = (n(fs[0]), n(fs[1]));
            assert!(
                a.dot(b) > 1.0 - slack,
                "edge {e} between faces {fs:?} ({:?} / {:?}) is not tangent at {p}: {a} vs {b}",
                r.faces[fs[0]],
                r.faces[fs[1]]
            );
        }
    }
}

pub(super) fn count(r: &Filleted, pred: impl Fn(&FilletFace) -> bool) -> usize {
    r.faces.iter().filter(|f| pred(f)).count()
}

pub(super) fn fillets(r: &Filleted) -> usize {
    count(r, |f| matches!(f, FilletFace::Fillet { .. }))
}

pub(super) fn corners(r: &Filleted) -> usize {
    count(r, |f| matches!(f, FilletFace::Corner { .. }))
}

/// The surfaces of the faces of one kind.
pub(super) fn surfaces(r: &Filleted, pred: impl Fn(&FilletFace) -> bool) -> Vec<Surface> {
    (0..r.faces.len())
        .filter(|&f| pred(&r.faces[f]))
        .map(|f| r.solid.faces[f].surface.clone())
        .collect()
}

pub(super) fn close(a: f64, b: f64, rel: f64) {
    assert!(
        (a - b).abs() <= rel * b.abs().max(1.0),
        "{a} != {b} (rel {})",
        (a - b).abs() / b.abs()
    );
}

/// Volume tolerance of curved results (tessellated at 512 segments).
pub(super) const CURVED: f64 = 1e-4;

/// The section area between two perpendicular faces and the ball.
pub(super) fn corner_area(r: f64) -> f64 {
    r * r * (1.0 - PI / 4.0)
}

#[test]
fn one_edge_of_a_box() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let r = fillet(&s, &[e], 2.0).unwrap();
    close(valid(&s, &r), 480.0 - corner_area(2.0) * 10.0, CURVED);
    assert_eq!(r.solid.faces.len(), 7);
    assert_eq!(r.solid.euler(), 2);
    assert_eq!(fillets(&r), 1);
    assert_eq!(r.edges, vec![e]);
    let cyl = surfaces(&r, |f| matches!(f, FilletFace::Fillet { .. }));
    let Surface::Cylinder(c) = cyl[0] else {
        panic!("not a cylinder: {cyl:?}");
    };
    assert!((c.radius - 2.0).abs() < 1e-12);
    assert!(c.frame.z.cross(DVec3::X).length() < 1e-12);
    // Naming: the fillet face names the edge; top, front and the two end
    // faces are trimmed, bottom and back are not.
    assert!(r.faces.contains(&FilletFace::Fillet {
        edge: e,
        merged: vec![]
    }));
    let fs = s.edge_faces(e);
    for f in &r.faces {
        if let FilletFace::Input { face, modified } = f {
            let n = s.faces[*face].plane().unwrap().normal();
            let expect = fs.contains(face) || n.x.abs() > 0.5;
            assert_eq!(*modified, expect, "face {face} ({n})");
        }
    }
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
    let r = fillet(&s, &[e], 1.5).unwrap();
    close(valid(&s, &r), v0 + corner_area(1.5) * 10.0, CURVED);
    assert_eq!(fillets(&r), 1);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 1);
    // The fillet face is a reversed cylinder around the line (3.5, y, 3.5).
    let f = r
        .faces
        .iter()
        .position(|f| matches!(f, FilletFace::Fillet { .. }))
        .unwrap();
    let Surface::Cylinder(c) = r.solid.faces[f].surface else {
        panic!("not a cylinder");
    };
    let o = c.frame.origin;
    let axis = o - c.frame.z * o.dot(c.frame.z);
    assert!((axis - DVec3::new(3.5, 0.0, 3.5)).length() < 1e-9, "{axis}");
    assert!((c.radius - 1.5).abs() < 1e-12);
}

#[test]
fn three_edges_at_a_box_corner_meet_in_a_sphere() {
    let (a, b, c, f) = (10.0, 8.0, 6.0, 1.5);
    let s = bx([0.0; 3], [a, b, c]);
    let edges = [
        edge(&s, [0.0, 0.0, 0.0], [a, 0.0, 0.0]),
        edge(&s, [0.0, 0.0, 0.0], [0.0, b, 0.0]),
        edge(&s, [0.0, 0.0, 0.0], [0.0, 0.0, c]),
    ];
    let r = fillet(&s, &edges, f).unwrap();
    let removed = corner_area(f) * (a + b + c - 3.0 * f) + f * f * f * (1.0 - PI / 6.0);
    close(valid(&s, &r), a * b * c - removed, CURVED);
    assert_eq!(r.solid.faces.len(), 10);
    assert_eq!(r.solid.euler(), 2);
    assert_eq!(fillets(&r), 3);
    assert_eq!(corners(&r), 1);
    let sph = surfaces(&r, |f| matches!(f, FilletFace::Corner { .. }));
    let Surface::Sphere(sp) = sph[0] else {
        panic!("not a sphere: {sph:?}");
    };
    assert!((sp.frame.origin - DVec3::splat(f)).length() < 1e-9);
    assert!((sp.radius - f).abs() < 1e-12);
    let v = s.vertices.iter().position(|p| p.length() < 1e-9).unwrap();
    assert!(r.faces.contains(&FilletFace::Corner { vertex: v }));
    // The patch is bounded by three quarter circles.
    let k = r
        .faces
        .iter()
        .position(|x| matches!(x, FilletFace::Corner { .. }))
        .unwrap();
    assert_eq!(r.solid.faces[k].loops.len(), 1);
    assert_eq!(r.solid.faces[k].loops[0].len(), 3);
}

#[test]
fn two_edges_at_a_corner_are_mitred() {
    let (a, b, c, f) = (10.0, 8.0, 6.0, 1.5);
    let s = bx([0.0; 3], [a, b, c]);
    let edges = [
        edge(&s, [0.0, 0.0, c], [a, 0.0, c]),
        edge(&s, [0.0, 0.0, c], [0.0, b, c]),
    ];
    let r = fillet(&s, &edges, f).unwrap();
    // The tools overlap in the corner by ∫ g(w)² dw = r³ (5/3 − π/2).
    let removed = corner_area(f) * (a + b) - f * f * f * (5.0 / 3.0 - PI / 2.0);
    close(valid_with(&s, &r, false), a * b * c - removed, CURVED);
    assert_eq!(r.solid.faces.len(), 8);
    assert_eq!(corners(&r), 0);
    // The two cylinders meet in an ellipse in the plane x = y.
    assert!(r
        .solid
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve::Ellipse(_))));
}

#[test]
fn every_edge_of_a_cube() {
    let (l, f) = (10.0, 1.5);
    let s = bx([0.0; 3], [l, l, l]);
    let all: Vec<EdgeId> = (0..s.edges.len()).collect();
    let r = fillet(&s, &all, f).unwrap();
    let removed = 12.0 * corner_area(f) * (l - 2.0 * f) + 8.0 * f * f * f * (1.0 - PI / 6.0);
    close(valid(&s, &r), l * l * l - removed, CURVED);
    assert_eq!(r.solid.faces.len(), 26);
    assert_eq!(fillets(&r), 12);
    assert_eq!(corners(&r), 8);
    assert_eq!(r.solid.euler(), 2);
}

#[test]
fn a_concave_corner_is_filled_with_a_sphere_patch() {
    // A cube with the octant [5, 10]³ cut away: three concave edges meet at
    // (5, 5, 5).
    let s = solid_of(subtract(&bx([0.0; 3], [10.0; 3]), &bx([5.0; 3], [6.0; 3])));
    let v0 = volume(&s);
    let p = [5.0, 5.0, 5.0];
    let edges = [
        edge(&s, p, [10.0, 5.0, 5.0]),
        edge(&s, p, [5.0, 10.0, 5.0]),
        edge(&s, p, [5.0, 5.0, 10.0]),
    ];
    let f = 1.0;
    let r = fillet(&s, &edges, f).unwrap();
    let added = 3.0 * corner_area(f) * (5.0 - f) + f * f * f * (1.0 - PI / 6.0);
    close(valid(&s, &r), v0 + added, CURVED);
    assert_eq!(fillets(&r), 3);
    assert_eq!(corners(&r), 1);
    let sph = surfaces(&r, |f| matches!(f, FilletFace::Corner { .. }));
    let Surface::Sphere(sp) = sph[0] else {
        panic!("not a sphere: {sph:?}");
    };
    assert!((sp.frame.origin - DVec3::splat(6.0)).length() < 1e-9);
}

#[test]
fn oblique_end_faces() {
    // A trapezoid pad: the fillet of the front top edge ends on the slanted
    // sides, so its length shrinks by 2y/3 at distance y from the front.
    let (t, f) = (5.0, 1.5);
    let s = pad(
        &[
            seg((0.0, 0.0), (10.0, 0.0)),
            seg((10.0, 0.0), (8.0, 6.0)),
            seg((8.0, 6.0), (2.0, 6.0)),
            seg((2.0, 6.0), (0.0, 0.0)),
        ],
        t,
    );
    let e = edge(&s, [0.0, 0.0, t], [10.0, 0.0, t]);
    let r = fillet(&s, &[e], f).unwrap();
    let removed = corner_area(f) * (10.0 - 2.0 * centroid(f) / 3.0);
    close(valid(&s, &r), 48.0 * t - removed, CURVED);
    assert_eq!(r.solid.faces.len(), 7);
}

/// The distance of the centroid of the section between two perpendicular
/// faces and the ball from either face.
pub(super) fn centroid(r: f64) -> f64 {
    r * (5.0 / 6.0 - PI / 4.0) / (1.0 - PI / 4.0)
}

pub(super) fn seg(a: (f64, f64), b: (f64, f64)) -> Curve2 {
    Curve2::Line {
        a: DVec2::new(a.0, a.1),
        b: DVec2::new(b.0, b.1),
    }
}

pub(super) fn arc(c: (f64, f64), s: (f64, f64), e: (f64, f64)) -> Curve2 {
    Curve2::Arc {
        center: DVec2::new(c.0, c.1),
        start: DVec2::new(s.0, s.1),
        end: DVec2::new(e.0, e.1),
    }
}

/// The pad of `curves` (in the XY plane) from 0 to `h`.
pub(super) fn pad(curves: &[Curve2], h: f64) -> Solid {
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

/// The volume of a ring of the corner section around a circle of radius
/// `rho` (Pappus): the centroid at `rho − centroid` (material inside the
/// circle) or `rho + centroid` (outside).
fn ring(rho: f64, f: f64, inside: bool) -> f64 {
    let c = if inside { -centroid(f) } else { centroid(f) };
    2.0 * PI * (rho + c) * corner_area(f)
}

#[test]
fn top_of_a_cylinder_is_a_torus() {
    let (rho, h, f) = (4.0, 6.0, 1.5);
    let s = cyl([0.0; 3], rho, h);
    let v0 = volume(&s);
    let e = circle(&s, [0.0, 0.0, h], rho);
    let r = fillet(&s, &[e], f).unwrap();
    close(valid(&s, &r), v0 - ring(rho, f, true), CURVED);
    assert_eq!(r.solid.faces.len(), 4);
    let tor = surfaces(&r, |f| matches!(f, FilletFace::Fillet { .. }));
    let Surface::Torus(t) = tor[0] else {
        panic!("not a torus: {tor:?}");
    };
    assert!((t.major - (rho - f)).abs() < 1e-9 && (t.minor - f).abs() < 1e-12);
    assert!((t.frame.origin - DVec3::new(0.0, 0.0, h - f)).length() < 1e-9);
}

#[test]
fn rim_of_a_hole_and_foot_of_a_boss() {
    let (rho, f) = (3.0, 1.0);
    // The hole: convex rim, material outside the circle.
    let s = solid_of(subtract(
        &bx([-10.0, -10.0, 0.0], [20.0, 20.0, 4.0]),
        &cyl([0.0, 0.0, -1.0], rho, 6.0),
    ));
    let v0 = volume(&s);
    let r = fillet(&s, &[circle(&s, [0.0, 0.0, 4.0], rho)], f).unwrap();
    close(valid(&s, &r), v0 - ring(rho, f, false), CURVED);
    // The boss: concave foot, the added material outside the circle; and its
    // convex top at the same time.
    let s = solid_of(unite(
        &bx([-10.0, -10.0, 0.0], [20.0, 20.0, 2.0]),
        &cyl([0.0, 0.0, 2.0], rho, 5.0),
    ));
    let v0 = volume(&s);
    let foot = circle(&s, [0.0, 0.0, 2.0], rho);
    let r = fillet(&s, &[foot], f).unwrap();
    close(valid(&s, &r), v0 + ring(rho, f, false), CURVED);
    let top = circle(&s, [0.0, 0.0, 7.0], rho);
    let r = fillet(&s, &[foot, top], f).unwrap();
    close(
        valid(&s, &r),
        v0 + ring(rho, f, false) - ring(rho, f, true),
        CURVED,
    );
    assert_eq!(fillets(&r), 2);
}

/// An arc between a plane and a cylinder ending on a plane through the axis
/// (the rim of a half disc, or of a flange cut by a radial notch) is a plain
/// corner, not one cut by another fillet, though its own faces are not all
/// planes: the fillet ends flush with that plane.
#[test]
fn the_rim_arc_of_a_half_disc_ends_on_the_cut() {
    let (rho, h, f) = (10.0, 6.0, 1.0);
    let s = solid_of(subtract(
        &cyl([0.0; 3], rho, h),
        &bx([-20.0, -20.0, -1.0], [40.0, 20.0, h + 2.0]),
    ));
    let v0 = volume(&s);
    close(v0, 0.5 * PI * rho * rho * h, CURVED);
    let r = fillet(&s, &[circle(&s, [0.0, 0.0, h], rho)], f).unwrap();
    close(valid(&s, &r), v0 - 0.5 * ring(rho, f, true), CURVED);
    assert_eq!(fillets(&r), 1);
}

#[test]
fn a_tangent_chain_is_filleted_as_one() {
    let (w, h, rc, t, f) = (20.0, 12.0, 3.0, 5.0, 1.0);
    let s = pad(&rounded(w, h, rc), t);
    let v0 = volume(&s);
    // One straight edge of the top rim: the whole rim follows.
    let e = edge(&s, [rc, 0.0, t], [w - rc, 0.0, t]);
    let r = fillet(&s, &[e], f).unwrap();
    assert_eq!(r.edges.len(), 8);
    assert_eq!(r.edges[0], e);
    let straight = 2.0 * (w + h) - 8.0 * rc;
    let removed = corner_area(f) * straight + ring(rc, f, true);
    close(valid(&s, &r), v0 - removed, CURVED);
    assert_eq!(fillets(&r), 8);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 8);
    let tori = surfaces(&r, |f| matches!(f, FilletFace::Fillet { .. }))
        .iter()
        .filter(|s| matches!(s, Surface::Torus(_)))
        .count();
    assert_eq!(tori, 4);

    // The concave floor of a rounded pocket.
    let block = bx([-5.0, -5.0, -4.0], [w + 10.0, h + 10.0, 8.0]);
    let pocket = solid_of(subtract(&block, &pad(&rounded(w, h, rc), 10.0)));
    let v0 = volume(&pocket);
    let e = edge(&pocket, [rc, 0.0, 0.0], [w - rc, 0.0, 0.0]);
    let r = fillet(&pocket, &[e], f).unwrap();
    assert_eq!(r.edges.len(), 8);
    close(valid(&pocket, &r), v0 + removed, CURVED);
}

#[test]
fn an_open_chain_line_arc_line() {
    // A block with one rounded vertical corner: the top rim's arc carries
    // its two tangent lines along, and the chain ends on the side faces.
    let (w, h, rc, t, f) = (10.0, 8.0, 3.0, 4.0, 1.0);
    let s = pad(
        &[
            seg((0.0, 0.0), (w, 0.0)),
            seg((w, 0.0), (w, h - rc)),
            arc((w - rc, h - rc), (w, h - rc), (w - rc, h)),
            seg((w - rc, h), (0.0, h)),
            seg((0.0, h), (0.0, 0.0)),
        ],
        t,
    );
    let v0 = volume(&s);
    let e = circle(&s, [w - rc, h - rc, t], rc);
    let r = fillet(&s, &[e], f).unwrap();
    assert_eq!(r.edges.len(), 3);
    assert_eq!(r.edges[0], e);
    let removed = corner_area(f) * (w + h - 2.0 * rc) + ring(rc, f, true) / 4.0;
    close(valid(&s, &r), v0 - removed, CURVED);
    assert_eq!(fillets(&r), 3);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 3);
}

#[test]
fn filleted_solids_go_on_through_booleans_and_fillets() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let r = fillet(&s, &[e], 2.0).unwrap();
    let v1 = valid(&s, &r);
    // Fillet a second, parallel edge of the result.
    let s2 = r.solid.clone();
    let e2 = edge(&s2, [0.0, 8.0, 6.0], [10.0, 8.0, 6.0]);
    let r2 = fillet(&s2, &[e2], 1.0).unwrap();
    close(valid(&s2, &r2), v1 - corner_area(1.0) * 10.0, CURVED);
    assert_eq!(fillets(&r2), 1);
    // Drill through the fillet face.
    let drilled = solid_of(subtract(&r2.solid, &cyl([5.0, 1.0, -1.0], 0.5, 10.0)));
    assert_eq!(check_solid(&drilled), Ok(()));
    if let Err(d) = check_solid_deep(&drilled) {
        panic!("deep check: {d:?}");
    }
}

#[test]
fn too_large_fillets_are_refused() {
    // The front face is 6 high: a radius of 6 consumes it, more reaches the
    // bottom.
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    for f in [6.0, 6.5, 9.0] {
        let res = fillet(&s, &[e], f);
        assert!(
            matches!(res, Err(FilletError::DoesNotFit { .. })),
            "{f}: {res:?}"
        );
    }
    let r = fillet(&s, &[e], 5.9).unwrap();
    close(valid(&s, &r), 480.0 - corner_area(5.9) * 10.0, CURVED);
    // Two fillets overlapping on a thin face.
    let plate = bx([0.0; 3], [10.0, 10.0, 1.0]);
    let edges = [
        edge(&plate, [0.0, 0.0, 1.0], [10.0, 0.0, 1.0]),
        edge(&plate, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
    ];
    assert!(matches!(
        fillet(&plate, &edges, 0.6),
        Err(FilletError::DoesNotFit { .. })
    ));
    let r = fillet(&plate, &edges, 0.4).unwrap();
    close(
        valid(&plate, &r),
        100.0 - 2.0 * corner_area(0.4) * 10.0,
        CURVED,
    );
    // A ball wider than the boss under it.
    let c = cyl([0.0; 3], 4.0, 6.0);
    let top = circle(&c, [0.0, 0.0, 6.0], 4.0);
    assert!(matches!(
        fillet(&c, &[top], 4.5),
        Err(FilletError::Unsupported { .. } | FilletError::DoesNotFit { .. })
    ));
}

/// The torus of these fillets would meet itself on the axis: the part of it
/// that is needed does not, and is swept.
#[test]
fn a_boss_is_rounded_by_more_than_half_its_radius() {
    let c = cyl([0.0; 3], 4.0, 6.0);
    let top = circle(&c, [0.0, 0.0, 6.0], 4.0);
    for r in [2.0f64, 3.0] {
        let f = fillet(&c, &[top], r).unwrap();
        let off = r.powi(3) * (0.5 - (PI / 4.0 - 1.0 / 3.0));
        let removed = 2.0 * PI * (4.0 * corner_area(r) - off);
        close(exact(&c, &f), 96.0 * PI - removed, 1e-7);
        assert_eq!(fillets(&f), 1);
    }
}

#[test]
fn the_flat_of_a_ball_is_filleted() {
    let s = solid_of(subtract(
        &crate::primitive::make_sphere(&Frame::WORLD, 4.0).unwrap(),
        &bx([-10.0, -10.0, 2.0], [20.0, 20.0, 10.0]),
    ));
    let rim = circle(&s, [0.0, 0.0, 2.0], 12f64.sqrt());
    let f = fillet(&s, &[rim], 0.5).unwrap();
    // The small ball's centre runs at z = 1.5 on the sphere of radius 3.5;
    // it leaves the large one at z = 1.5 * 4 / 3.5.
    let (z0, n) = (1.5 * 4.0 / 3.5, 100_000);
    let h = (2.0 - z0) / n as f64;
    let removed: f64 = (0..n)
        .map(|k| {
            let z = z0 + (k as f64 + 0.5) * h;
            let ball = 10f64.sqrt() + (0.25 - (z - 1.5) * (z - 1.5)).sqrt();
            PI * h * (16.0 - z * z - ball * ball)
        })
        .sum();
    close(exact(&s, &f), integrated(&s) - removed, 1e-7);
}

#[test]
fn bad_requests_are_errors() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    assert_eq!(fillet(&s, &[], 1.0), Err(FilletError::NoEdges));
    assert_eq!(fillet(&s, &[99], 1.0), Err(FilletError::UnknownEdge(99)));
    for f in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(fillet(&s, &[e], f), Err(FilletError::BadRadius));
    }
}

#[test]
fn unsupported_edges_name_their_faces() {
    // A seam.
    let c = cyl([0.0; 3], 4.0, 6.0);
    let seam = (0..c.edges.len()).find(|&e| c.edges[e].seam).unwrap();
    assert!(matches!(
        fillet(&c, &[seam], 0.5),
        Err(FilletError::Unsupported { .. })
    ));
    // Convex and concave fillets meeting at a vertex of an L.
    let l = l_shape();
    let edges = [
        edge(&l, [2.0, 0.0, 2.0], [2.0, 10.0, 2.0]),
        edge(&l, [2.0, 0.0, 2.0], [10.0, 0.0, 2.0]),
    ];
    match fillet(&l, &edges, 0.5) {
        Err(FilletError::UnsupportedVertex { vertex, faces, .. }) => {
            assert!((l.vertices[vertex] - DVec3::new(2.0, 0.0, 2.0)).length() < 1e-9);
            assert_eq!(faces.len(), 3);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn random_rotated_boxes() {
    let mut rng = Lcg(17);
    for k in 0..8 {
        let frame = random_frame(&mut rng);
        let (a, b, c) = (
            rng.range(4.0, 12.0),
            rng.range(4.0, 12.0),
            rng.range(4.0, 12.0),
        );
        let f = rng.range(0.2, 1.8);
        let s = make_box(&frame, a, b, c).unwrap();
        let o = frame.origin;
        let p = |x: f64, y: f64, z: f64| {
            let q = o + frame.x * x + frame.y * y + frame.z * z;
            [q.x, q.y, q.z]
        };
        let r = if k % 2 == 0 {
            // One edge.
            let e = edge(&s, p(0.0, 0.0, c), p(a, 0.0, c));
            let r = fillet(&s, &[e], f).unwrap();
            close(valid(&s, &r), a * b * c - corner_area(f) * a, CURVED);
            r
        } else {
            // A corner.
            let edges = [
                edge(&s, p(a, b, c), p(0.0, b, c)),
                edge(&s, p(a, b, c), p(a, 0.0, c)),
                edge(&s, p(a, b, c), p(a, b, 0.0)),
            ];
            let r = fillet(&s, &edges, f).unwrap();
            let removed = corner_area(f) * (a + b + c - 3.0 * f) + f * f * f * (1.0 - PI / 6.0);
            close(valid(&s, &r), a * b * c - removed, CURVED);
            r
        };
        assert_eq!(r.solid.euler(), 2, "{k}");
    }
}

#[test]
fn acute_and_obtuse_edges() {
    // A wedge prism: the edge angle ψ between the faces gives the section
    // area r²(cot(ψ/2) − (π − ψ)/2).
    for deg in [30.0f64, 60.0, 120.0, 150.0] {
        let psi = deg.to_radians();
        let (l, depth, f) = (12.0, 5.0, 0.8);
        // Triangle with the angle ψ at the origin, legs of length l.
        let q = (l * psi.cos(), l * psi.sin());
        let s = pad(
            &[
                seg((0.0, 0.0), (l, 0.0)),
                seg((l, 0.0), q),
                seg(q, (0.0, 0.0)),
            ],
            depth,
        );
        let v0 = volume(&s);
        let e = edge(&s, [0.0, 0.0, 0.0], [0.0, 0.0, depth]);
        let r = fillet(&s, &[e], f).unwrap();
        let area = f * f * (1.0 / (psi / 2.0).tan() - (PI - psi) / 2.0);
        close(valid(&s, &r), v0 - area * depth, CURVED);
    }
}
