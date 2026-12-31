// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shell tests (docs/design/shell.md §6): volumes against hand values.

use super::*;
use crate::boolean::unite;
use crate::brep::EdgeId;
use crate::check::check_solid_deep;
use crate::curve::Curve;
use crate::fillet::fillet;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere};
use crate::surface::Surface;
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

pub(super) fn at(x: f64, y: f64, z: f64) -> Frame {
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

/// The planar face with outward normal `n` through `p`.
pub(super) fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    let (p, n) = (DVec3::from(p), DVec3::from(n));
    (0..s.faces.len())
        .find(|&f| match s.faces[f].plane() {
            Some(pl) => {
                pl.normal().dot(n) > 1.0 - 1e-9 && pl.normal().dot(p - pl.origin).abs() < 1e-9
            }
            None => false,
        })
        .expect("no such face")
}

/// The straight edge from `a` to `b` (either direction).
pub(super) fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
    let (a, b) = (DVec3::from(a), DVec3::from(b));
    let near = |p: DVec3, q: DVec3| (p - q).length() < 1e-6;
    (0..s.edges.len())
        .find(|&e| {
            let (p, q) = (s.vertices[s.edges[e].start], s.vertices[s.edges[e].end]);
            matches!(s.edges[e].curve, Curve::Line(_))
                && ((near(p, a) && near(q, b)) || (near(p, b) && near(q, a)))
        })
        .unwrap_or_else(|| panic!("no edge {a} – {b}"))
}

/// Every property a shell must have; returns its exact volume.
pub(super) fn valid(r: &Shelled) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 64));
    solid_properties(s).expect("measurable").volume
}

pub(super) fn close(a: f64, b: f64, rel: f64) {
    assert!(
        (a - b).abs() <= rel * b.abs().max(1.0),
        "{a} != {b} (rel {})",
        (a - b).abs() / b.abs()
    );
}

pub(super) fn inner(r: &Shelled) -> usize {
    r.faces
        .iter()
        .filter(|f| matches!(f, ShellFace::Inner { .. }))
        .count()
}

pub(super) const EXACT: f64 = 1e-9;

#[test]
fn offset_surfaces_are_exact() {
    let c = cyl([0.0; 3], 5.0, 10.0);
    let side = (0..c.faces.len())
        .find(|&f| matches!(c.faces[f].surface, Surface::Cylinder(_)))
        .unwrap();
    match offset_surface(&c.faces[side].surface, -2.0).unwrap() {
        Surface::Cylinder(k) => assert!((k.radius - 3.0).abs() < 1e-12),
        s => panic!("{s:?}"),
    }
    assert_eq!(
        offset_surface(&c.faces[side].surface, -5.0),
        Err(SurfaceOffsetError::Vanishes { radius: 5.0 })
    );
    // A cone moved along its normal stays a cone of the same half angle;
    // every point moved by d lies on it.
    let k = make_cone(&at(0.0, 0.0, 0.0), 6.0, 2.0, 8.0).unwrap();
    let f = (0..k.faces.len())
        .find(|&f| matches!(k.faces[f].surface, Surface::Cone(_)))
        .unwrap();
    let s = &k.faces[f].surface;
    for d in [-1.5, 0.7, -2.0] {
        let o = offset_surface(s, d).unwrap();
        for uv in [glam::DVec2::new(0.3, 1.0), glam::DVec2::new(2.0, 6.0)] {
            let q = s.eval(uv) + s.normal(uv) * d;
            assert!(o.distance(q) < 1e-9, "d {d}: {}", o.distance(q));
        }
    }
}

#[test]
fn open_box() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![top])).unwrap();
    close(valid(&r), 1600.0 - 18.0 * 8.0 * 7.0, EXACT);
    // The rim of the top, five outer and five inner walls.
    assert_eq!(r.solid.faces.len(), 11);
    assert_eq!(inner(&r), 5);
    assert_eq!(r.solid.lumps.len(), 1);
}

#[test]
fn closed_box_is_hollow() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0)).unwrap();
    close(valid(&r), 1600.0 - 18.0 * 8.0 * 6.0, EXACT);
    assert_eq!(r.solid.shells.len(), 2, "an outer shell and a void");
    assert_eq!(inner(&r), 6);
}

#[test]
fn outside_thickness() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    // Outside only: the walls grow out of the part, its volume is the hole.
    let r = shell(&s, &ShellSpec::new(0.0, 1.0).with_removed(vec![top])).unwrap();
    close(valid(&r), 22.0 * 12.0 * 9.0 - 1600.0, EXACT);
    let r = shell(&s, &ShellSpec::new(1.0, 1.0).with_removed(vec![top])).unwrap();
    close(valid(&r), 22.0 * 12.0 * 9.0 - 18.0 * 8.0 * 7.0, EXACT);
}

#[test]
fn other_thickness_face() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let spec = ShellSpec::new(1.0, 0.0)
        .with_removed(vec![top])
        .with_other(bottom, 3.0);
    let r = shell(&s, &spec).unwrap();
    close(valid(&r), 1600.0 - 18.0 * 8.0 * 5.0, EXACT);
}

#[test]
fn two_faces_removed() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![top, front])).unwrap();
    close(valid(&r), 1600.0 - 18.0 * 9.0 * 7.0, EXACT);
}

#[test]
fn cylinder_cup() {
    let s = cyl([0.0; 3], 10.0, 20.0);
    let top = plane_face(&s, [0.0, 0.0, 20.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(2.0, 0.0).with_removed(vec![top])).unwrap();
    close(valid(&r), PI * (100.0 * 20.0 - 64.0 * 18.0), EXACT);
}

#[test]
fn hollow_sphere() {
    let s = make_sphere(&at(1.0, 2.0, 3.0), 10.0).unwrap();
    let r = shell(&s, &ShellSpec::new(1.5, 0.0)).unwrap();
    let v = 4.0 / 3.0 * PI * (1000.0 - 8.5f64.powi(3));
    close(valid(&r), v, 1e-7);
}

#[test]
fn cone_cup() {
    // A frustum, radius 10 at the bottom, 6 at the top, height 12; the top
    // removed. The inner cone is the outer one moved in by t along its
    // normal: its radius at the same height is smaller by t / cos α.
    let s = make_cone(&at(0.0, 0.0, 0.0), 10.0, 6.0, 12.0).unwrap();
    let top = plane_face(&s, [0.0, 0.0, 12.0], [0.0, 0.0, 1.0]);
    let t = 1.0;
    let r = shell(&s, &ShellSpec::new(t, 0.0).with_removed(vec![top])).unwrap();
    let alpha = (4.0f64 / 12.0).atan();
    let frustum = |r0: f64, r1: f64, h: f64| PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1);
    let shrink = t / alpha.cos();
    // Inner radius at height z: 10 − z·tan α − shrink, from z = t to 12.
    let ri = |z: f64| 10.0 - z * alpha.tan() - shrink;
    let v = frustum(10.0, 6.0, 12.0) - frustum(ri(t), ri(12.0), 12.0 - t);
    close(valid(&r), v, EXACT);
}

/// A bracket: an L of two blocks, a concave edge inside the L.
fn l_block() -> Solid {
    let a = bx([0.0; 3], [20.0, 10.0, 4.0]);
    let b = bx([0.0; 3], [4.0, 10.0, 20.0]);
    unite(&a, &b).unwrap().solid().unwrap().clone()
}

#[test]
fn l_bracket_closed() {
    let s = l_block();
    let r = shell(&s, &ShellSpec::new(1.0, 0.0)).unwrap();
    // The inner walls meet sharply at the concave edge too.
    let outer = 20.0 * 10.0 * 4.0 + 4.0 * 10.0 * 16.0;
    let cavity = 18.0 * 8.0 * 2.0 + 2.0 * 8.0 * 16.0;
    close(valid(&r), outer - cavity, EXACT);
}

#[test]
fn l_bracket_open_end() {
    let s = l_block();
    let back = plane_face(&s, [0.0, 10.0, 0.0], [0.0, 1.0, 0.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![back])).unwrap();
    let outer = 20.0 * 10.0 * 4.0 + 4.0 * 10.0 * 16.0;
    let cavity = 18.0 * 9.0 * 2.0 + 2.0 * 9.0 * 16.0;
    close(valid(&r), outer - cavity, EXACT);
}

/// A box with its four vertical edges rounded with `r`.
fn rounded_box(r: f64) -> Solid {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let edges = [
        edge(&s, [0.0, 0.0, 0.0], [0.0, 0.0, 8.0]),
        edge(&s, [20.0, 0.0, 0.0], [20.0, 0.0, 8.0]),
        edge(&s, [20.0, 10.0, 0.0], [20.0, 10.0, 8.0]),
        edge(&s, [0.0, 10.0, 0.0], [0.0, 10.0, 8.0]),
    ];
    fillet(&s, &edges, r).unwrap().solid
}

#[test]
fn rounded_box_open() {
    let s = rounded_box(3.0);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![top])).unwrap();
    let area = |w: f64, d: f64, r: f64| w * d - (4.0 - PI) * r * r;
    let v = area(20.0, 10.0, 3.0) * 8.0 - area(18.0, 8.0, 2.0) * 7.0;
    close(valid(&r), v, EXACT);
}

#[test]
fn housing_with_rounded_bottom() {
    // Vertical and bottom edges rounded (sphere corners): the cavity is the
    // same housing made from the box moved in by t with radius r − t.
    let rounded = |o: [f64; 3], d: [f64; 3], r: f64| {
        let s = bx(o, d);
        let (x0, y0, z0) = (o[0], o[1], o[2]);
        let (x1, y1, z1) = (o[0] + d[0], o[1] + d[1], o[2] + d[2]);
        let edges = [
            edge(&s, [x0, y0, z0], [x0, y0, z1]),
            edge(&s, [x1, y0, z0], [x1, y0, z1]),
            edge(&s, [x1, y1, z0], [x1, y1, z1]),
            edge(&s, [x0, y1, z0], [x0, y1, z1]),
            edge(&s, [x0, y0, z0], [x1, y0, z0]),
            edge(&s, [x1, y0, z0], [x1, y1, z0]),
            edge(&s, [x1, y1, z0], [x0, y1, z0]),
            edge(&s, [x0, y1, z0], [x0, y0, z0]),
        ];
        fillet(&s, &edges, r).unwrap().solid
    };
    let s = rounded([0.0; 3], [30.0, 20.0, 12.0], 4.0);
    let top = plane_face(&s, [0.0, 0.0, 12.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.5, 0.0).with_removed(vec![top])).unwrap();
    let cavity = rounded([1.5, 1.5, 1.5], [27.0, 17.0, 10.5], 2.5);
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    close(valid(&r), volume(&s) - volume(&cavity), 1e-8);
}

#[test]
fn block_with_a_hole() {
    // A block with a through hole, the top removed: the hole becomes a tube
    // whose wall is the thickness.
    let b = bx([0.0; 3], [30.0, 20.0, 10.0]);
    let h = cyl([15.0, 10.0, -1.0], 3.0, 12.0);
    let s = crate::boolean::subtract(&b, &h)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let top = plane_face(&s, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![top])).unwrap();
    let part = 6000.0 - PI * 9.0 * 10.0;
    let cavity = 28.0 * 18.0 * 9.0 - PI * 16.0 * 9.0;
    close(valid(&r), part - cavity, EXACT);
}

#[test]
fn other_face_with_an_outside_thickness() {
    // An open box, 1 inside, the side at x = 0 also 2 outside: the outer side
    // moves to x = -2, the cavity stays.
    let b = bx([0.0; 3], [30.0, 20.0, 10.0]);
    let top = plane_face(&b, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let side = plane_face(&b, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    let spec = ShellSpec::new(1.0, 0.0)
        .with_removed(vec![top])
        .with_other_outside(side, 2.0);
    let r = shell(&b, &spec).unwrap();
    close(valid(&r), 32.0 * 20.0 * 10.0 - 28.0 * 18.0 * 9.0, EXACT);
}

#[test]
fn block_with_an_oblique_hole() {
    // A hole drilled at an angle to the removed floor. The floor's normal leans
    // across the hole's seam, so the seam's lower vertex is found on the offset
    // seam, not where the walls meet nearest the linear prediction.
    let b = bx([0.0; 3], [30.0, 20.0, 10.0]);
    let axis = DVec3::new(0.2, 0.0, 1.0).normalize();
    let frame = Frame::new(DVec3::new(15.0, 10.0, 5.0) - axis * 7.0, axis, DVec3::Y).unwrap();
    let h = make_cylinder(&frame, 3.0, 14.0).unwrap();
    let s = crate::boolean::subtract(&b, &h)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![bottom])).unwrap();
    let v = valid(&r);
    let full = solid_properties(&s).unwrap().volume;
    assert!(v > 0.0 && v < full, "{v} of {full}");
}

#[test]
fn round_thinner_than_the_wall_is_refused() {
    let s = rounded_box(1.0);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let e = shell(&s, &ShellSpec::new(1.5, 0.0).with_removed(vec![top])).unwrap_err();
    assert!(
        matches!(e, ShellError::Curvature { radius, face } if (radius - 1.0).abs() < 1e-9
            && matches!(s.faces[face].surface, Surface::Cylinder(_))),
        "{e:?}"
    );
}

#[test]
fn too_thick_is_refused() {
    let s = bx([0.0; 3], [20.0, 10.0, 2.0]);
    let e = shell(&s, &ShellSpec::new(1.5, 0.0)).unwrap_err();
    assert!(matches!(e, ShellError::DoesNotFit { .. }), "{e:?}");
}

/// Volume taken off by rounding the circular edge of radius `big` with a
/// round of `r` (Pappus: the corner region revolved).
fn round_ring(big: f64, r: f64) -> f64 {
    let c = big - r;
    2.0 * PI * (r * r * (c + r / 2.0) - PI * r * r / 4.0 * (c + 4.0 * r / (3.0 * PI)))
}

#[test]
fn removed_face_with_a_rounded_rim() {
    // One top edge rounded, the top removed: the round keeps its wall and
    // the opening follows the tangent edge (a rim at y = 2 from z = 7 to 8).
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let e1 = edge(&s, [0.0, 0.0, 8.0], [20.0, 0.0, 8.0]);
    let s = fillet(&s, &[e1], 2.0).unwrap().solid;
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![top])).unwrap();
    let outer = 1600.0 - (4.0 - PI) * 20.0;
    let closed = 18.0 * 8.0 * 6.0 - (1.0 - PI / 4.0) * 18.0;
    let opening = 18.0 * 7.0 * 1.0;
    close(valid(&r), outer - closed - opening, EXACT);
    // The round keeps its outer side and gets an inner wall.
    let round = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
        .unwrap();
    for side in [true, false] {
        assert!(r.faces.iter().any(|x| match x {
            ShellFace::Outer { face, .. } => side && *face == round,
            ShellFace::Inner { face, .. } => !side && *face == round,
        }));
    }
    assert!(!r
        .faces
        .iter()
        .any(|x| matches!(x, ShellFace::Inner { face, .. } if *face == top)));
}

#[test]
fn cup_with_a_rounded_rim() {
    // A disc rounded all round its top (a torus), the top removed.
    let s = cyl([0.0; 3], 10.0, 10.0);
    let rim = (0..s.edges.len())
        .find(|&e| s.edges[e].is_closed() && s.vertices[s.edges[e].start].z > 9.0)
        .unwrap();
    let s = fillet(&s, &[rim], 2.0).unwrap().solid;
    let top = plane_face(&s, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    for outside in [0.0, 0.5] {
        let r = shell(&s, &ShellSpec::new(1.0, outside).with_removed(vec![top])).unwrap();
        let o = outside;
        let outer = PI * (10.0 + o).powi(2) * (10.0 + 2.0 * o) - round_ring(10.0 + o, 2.0 + o);
        let closed = PI * 81.0 * 8.0 - round_ring(9.0, 1.0);
        let opening = PI * 64.0 * (1.0 + o);
        close(valid(&r), outer - closed - opening, EXACT);
    }
}

/// A box at `o` of size `d` with all twelve edges rounded with `r`.
fn all_rounded(o: [f64; 3], d: [f64; 3], r: f64) -> Solid {
    let s = bx(o, d);
    let edges: Vec<EdgeId> = (0..s.edges.len()).collect();
    fillet(&s, &edges, r).unwrap().solid
}

#[test]
fn housing_rounded_all_round_open_at_the_top() {
    // Every edge rounded (sphere corners), the top removed: the cavity is
    // the same housing moved in, opened by the top's offset (22 × 12).
    let s = all_rounded([0.0; 3], [30.0, 20.0, 12.0], 4.0);
    let top = plane_face(&s, [0.0, 0.0, 12.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.5, 0.0).with_removed(vec![top])).unwrap();
    let cavity = all_rounded([1.5, 1.5, 1.5], [27.0, 17.0, 9.0], 2.5);
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    let opening = 22.0 * 12.0 * 1.5;
    close(valid(&r), volume(&s) - volume(&cavity) - opening, 1e-8);
}

#[test]
fn a_top_between_rounds_of_different_thicknesses_is_opened() {
    // The top is tangent to two rounds; one wall is 1.5 thick, the rest 1.
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let e1 = edge(&s, [0.0, 0.0, 8.0], [20.0, 0.0, 8.0]);
    let e2 = edge(&s, [0.0, 10.0, 8.0], [20.0, 10.0, 8.0]);
    let s = fillet(&s, &[e1, e2], 2.0).unwrap().solid;
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let round = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
        .unwrap();
    // The section across the rounds, times the length.
    let outer = 80.0 - 2.0 * (1.0 - PI / 4.0) * 4.0;
    let inner = 48.0 - 2.0 * (1.0 - PI / 4.0);
    let opening = 6.0;
    let v0 = 20.0 * outer - 18.0 * (inner + opening);
    let spec = ShellSpec::new(1.0, 0.0).with_removed(vec![top]);
    close(valid(&shell(&s, &spec).unwrap()), v0, EXACT);
    // The thicker round leaves a quarter ring from 1 down to 0.5.
    let r = shell(&s, &spec.with_other(round, 1.5)).unwrap();
    close(valid(&r), v0 + 18.0 * PI / 4.0 * 0.75, EXACT);
}

#[test]
fn bad_requests() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let all: Vec<FaceId> = (0..s.faces.len()).collect();
    assert_eq!(
        shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(all)),
        Err(ShellError::AllFacesRemoved)
    );
    assert_eq!(
        shell(&s, &ShellSpec::new(0.0, 0.0)),
        Err(ShellError::NoWall { face: 0 })
    );
    assert!(matches!(
        shell(&s, &ShellSpec::new(-1.0, 0.0)),
        Err(ShellError::BadValue(_))
    ));
    assert_eq!(
        shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![99])),
        Err(ShellError::UnknownFace(99))
    );
}

#[test]
fn tee_of_two_cylinders() {
    // A pipe tee: a horizontal cylinder and a thinner vertical one, joined
    // along a general intersection curve (a marched edge). The cavity is the
    // same tee made of the cylinders moved in by t.
    let tee = |r1: f64, r2: f64, t: f64| {
        let horizontal = make_cylinder(
            &Frame::new(DVec3::new(-20.0 + t, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap(),
            r1,
            40.0 - 2.0 * t,
        )
        .unwrap();
        let vertical = cyl([0.0, 0.0, 0.0], r2, 18.0 - t);
        unite(&horizontal, &vertical)
            .unwrap()
            .solid()
            .unwrap()
            .clone()
    };
    let s = tee(10.0, 4.0, 0.0);
    assert!(s
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve::Intersection(_))));
    let r = shell(&s, &ShellSpec::new(1.0, 0.0)).unwrap();
    let cavity = tee(9.0, 3.0, 1.0);
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    close(valid(&r), volume(&s) - volume(&cavity), 1e-6);
}

#[test]
fn a_spline_wall_is_shelled_open_and_closed() {
    use crate::prism::prism;
    use crate::profile::{find_loops, regions, Curve2};
    let blob = Curve2::Spline {
        points: [
            (8.0, 6.0),
            (22.0, 3.0),
            (33.0, 9.0),
            (27.0, 16.0),
            (12.0, 15.0),
        ]
        .iter()
        .map(|&(x, y)| glam::DVec2::new(x, y))
        .collect(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let s = prism(&Plane::XY, &regions(&find_loops(&[blob], 1e-6)), 0.0, 7.0).0;
    let props = solid_properties(&s).unwrap();
    let area = props.volume / 7.0;
    let around = (props.area - 2.0 * area) / 7.0;
    // The curve parallel to a closed one of length L at distance t inside
    // it leaves the area A - L t + pi t^2.
    let inside = area - around + PI;
    let r = shell(&s, &ShellSpec::new(1.0, 0.0)).unwrap();
    close(valid(&r), props.volume - inside * 5.0, 1e-6);
    let top = plane_face(&s, [0.0, 0.0, 7.0], [0.0, 0.0, 1.0]);
    let r = shell(&s, &ShellSpec::new(1.0, 0.0).with_removed(vec![top])).unwrap();
    close(valid(&r), props.volume - inside * 6.0, 1e-6);
}

/// Composite Simpson rule of `f` over a rectangle (`n` even).
pub(crate) fn simpson2(f: &dyn Fn(f64, f64) -> f64, x: [f64; 2], y: [f64; 2], n: usize) -> f64 {
    let w = |k: usize| {
        if k == 0 || k == n {
            1.0
        } else if k % 2 == 1 {
            4.0
        } else {
            2.0
        }
    };
    let (hx, hy) = ((x[1] - x[0]) / n as f64, (y[1] - y[0]) / n as f64);
    let mut sum = 0.0;
    for i in 0..=n {
        for j in 0..=n {
            sum += w(i) * w(j) * f(x[0] + hx * i as f64, y[0] + hy * j as f64);
        }
    }
    sum * hx * hy / 9.0
}

/// The height at `(x, y)` of face `f` of `s` moved by `t` along its
/// outward normal: the exact offset point found by Newton steps on the
/// face's parameters (its extension past the domain included).
pub(crate) fn offset_height(s: &Solid, f: FaceId, t: f64, x: f64, y: f64) -> f64 {
    let face = &s.faces[f];
    let Surface::Bspline(b) = &face.surface else {
        panic!("not a free-form face")
    };
    let at = |uv: DVec2| b.eval(uv) + face.normal(uv) * t;
    let [du, dv] = b.domain();
    let mut uv = DVec2::new(
        du[0] + (du[1] - du[0]) * x / 20.0,
        dv[0] + (dv[1] - dv[0]) * y / 16.0,
    );
    for _ in 0..30 {
        let p = at(uv);
        let r = DVec2::new(p.x - x, p.y - y);
        if r.length() < 1e-13 {
            break;
        }
        let h = 1e-6;
        let pu = (at(uv + DVec2::X * h) - at(uv - DVec2::X * h)) / (2.0 * h);
        let pv = (at(uv + DVec2::Y * h) - at(uv - DVec2::Y * h)) / (2.0 * h);
        let det = pu.x * pv.y - pu.y * pv.x;
        uv -= DVec2::new(pv.y * r.x - pv.x * r.y, -pu.y * r.x + pu.x * r.y) / det;
    }
    at(uv).z
}

#[test]
fn free_form_faces_are_offset() {
    use crate::testing::{sample_block, tube};
    let block = sample_block();
    for d in [1.0, -1.0] {
        let Ok(Surface::Bspline(o)) = offset_surface(&block.faces[5].surface, d) else {
            panic!("no offset by {d}")
        };
        let Surface::Bspline(b) = &block.faces[5].surface else {
            unreachable!()
        };
        let uv = DVec2::new(0.3, 0.6);
        let exact = b.eval(uv) + b.normal(uv) * d;
        assert!(o.eval(uv).distance(exact) <= crate::bspline::OFFSET_TOLERANCE);
    }
    let t = Surface::Bspline(std::sync::Arc::new(tube()));
    assert!(matches!(offset_surface(&t, -1.0), Ok(Surface::Bspline(_))));
}

#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
#[test]
fn free_form_block_opened_at_the_top_and_at_the_bottom() {
    let block = crate::testing::sample_block();
    let top = 5;
    let bottom = plane_face(&block, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let volume = crate::testing::SAMPLE_BLOCK_VOLUME;
    // Open at the free-form top: the walls run up to it.
    let r = shell(&block, &ShellSpec::new(1.0, 0.0).with_removed(vec![top])).unwrap();
    let h = |x: f64, y: f64| offset_height(&block, top, 0.0, x, y) - 1.0;
    close(
        valid(&r),
        volume - simpson2(&h, [1.0, 19.0], [1.0, 15.0], 60),
        1e-7,
    );
    // Open at the bottom: the free-form top gets a fitted inner wall.
    let r = shell(&block, &ShellSpec::new(1.0, 0.0).with_removed(vec![bottom])).unwrap();
    assert_eq!(inner(&r), 5);
    let h = |x: f64, y: f64| offset_height(&block, top, -1.0, x, y);
    close(
        valid(&r),
        volume - simpson2(&h, [1.0, 19.0], [1.0, 15.0], 60),
        1e-7,
    );
}

/// The area and length of a closed planar curve (Gauss–Legendre on its
/// knot spans).
fn area_and_length(c: &crate::bspline::BsplineCurve) -> (f64, f64) {
    let g = [
        (-0.906_179_845_938_664, 0.236_926_885_056_189),
        (-0.538_469_310_105_683, 0.478_628_670_499_366),
        (0.0, 0.568_888_888_888_889),
        (0.538_469_310_105_683, 0.478_628_670_499_366),
        (0.906_179_845_938_664, 0.236_926_885_056_189),
    ];
    let [a, b] = c.domain();
    let n = 400;
    let (mut area, mut len) = (0.0, 0.0);
    for k in 0..n {
        let (t0, t1) = (
            a + (b - a) * k as f64 / n as f64,
            a + (b - a) * (k + 1) as f64 / n as f64,
        );
        for &(x, w) in &g {
            let t = 0.5 * (t0 + t1) + 0.5 * (t1 - t0) * x;
            let (p, d) = (c.eval(t), c.d1(t));
            let jw = 0.5 * (t1 - t0) * w;
            area += 0.5 * (p.x * d.y - p.y * d.x) * jw;
            len += d.length() * jw;
        }
    }
    (area, len)
}

#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
#[test]
fn free_form_tube_opened_at_both_ends() {
    let s = crate::testing::tube_solid();
    let side = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Bspline(_)))
        .unwrap();
    let caps: Vec<FaceId> = (0..s.faces.len()).filter(|&f| f != side).collect();
    let t = 1.0;
    let r = shell(&s, &ShellSpec::new(t, 0.0).with_removed(caps)).unwrap();
    // The wall is the band between the section and its inner parallel
    // curve: area L·t − π·t² (no cusps), 10 high.
    let (area, len) = area_and_length(&crate::testing::tube().iso(1, 0.0).unwrap());
    close(solid_properties(&s).unwrap().volume, 10.0 * area, 1e-9);
    close(valid(&r), 10.0 * (len * t - PI * t * t), 1e-7);
}

#[test]
fn free_form_wall_thicker_than_its_round_is_refused() {
    let s = crate::testing::tube_solid();
    let side = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Bspline(_)))
        .unwrap();
    let Surface::Bspline(b) = &s.faces[side].surface else {
        unreachable!()
    };
    let caps: Vec<FaceId> = (0..s.faces.len()).filter(|&f| f != side).collect();
    // The bumps of the section are rounds of about this radius.
    let t = 2.4 * b.min_radius();
    let e = shell(&s, &ShellSpec::new(t, 0.0).with_removed(caps)).unwrap_err();
    assert!(
        matches!(e, ShellError::Curvature { face, .. } if face == side),
        "{e:?}"
    );
}

/// A tube of radius 2 swept along a planar cubic spline that leaves the
/// origin along x (a rib along a spline: free-form side faces, planar
/// caps), with the indices of its caps.
fn spline_pipe() -> (Solid, Vec<FaceId>) {
    use crate::bspline::Bspline;
    use crate::profile::{find_loops, regions, Curve2};
    use crate::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec, SweepTag};
    let pts = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(15.0, 0.0, 0.0),
        DVec3::new(28.0, 9.0, 0.0),
        DVec3::new(36.0, 22.0, 0.0),
    ];
    let c = Bspline::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        pts.to_vec(),
        None,
    )
    .unwrap();
    let yz = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let profile = Curve2::Circle {
        center: DVec2::ZERO,
        radius: 2.0,
    };
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(std::sync::Arc::new(c))],
        closed: false,
    };
    let regions = regions(&find_loops(&[profile], 1e-9));
    let s = sweep(&yz, &regions, &path, &SweepSpec::new(Control::KeepAngle)).unwrap();
    let caps = (0..s.tags.len())
        .filter(|&f| !matches!(s.tags[f], SweepTag::Side { .. }))
        .collect();
    (s.solid, caps)
}

#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
#[test]
fn a_rib_along_a_spline_opened_at_both_ends() {
    let (s, caps) = spline_pipe();
    let r = shell(&s, &ShellSpec::new(0.5, 0.0).with_removed(caps)).unwrap();
    // Both side halves keep an outer and get an inner wall; each cap
    // leaves its rim, a ring. The section stays perpendicular to the path,
    // so the volumes go as the section areas: (2² − 1.5²) / 2².
    assert_eq!(r.solid.faces.len(), 6);
    assert_eq!(inner(&r), 2);
    let full = solid_properties(&s).unwrap().volume;
    close(valid(&r) / full, 1.75 / 4.0, 1e-6);
}

/// The area a round of radius `r` cuts from a square corner in a horizontal
/// section, when the round is a cylinder whose axis leans so that it makes
/// `c` = cos(angle to the vertical) and lies in the corner's bisecting
/// vertical plane: the section is an ellipse, a circle of radius `r` once
/// the bisector direction is scaled by `c`; the corner's half angle α
/// there has tan α = 1 / c, and the area between the tangent lines and the
/// circle is r² / tan α − r² (π − 2α) / 2, scaled back by 1 / c.
fn leaning_corner(r: f64, c: f64) -> f64 {
    let alpha = (1.0 / c).atan();
    (r * r / alpha.tan() - r * r * (PI - 2.0 * alpha) / 2.0) / c
}

#[test]
fn closed_shell_of_a_drafted_box_with_rounded_corners() {
    // Pad 120 × 80 × 40, sides drafted 2° about the top, the four corner edges
    // rounded R8, shelled 2.5 with no face removed.
    let s = bx([0.0; 3], [120.0, 80.0, 40.0]);
    let a = 2f64.to_radians();
    let sides = vec![
        plane_face(&s, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        plane_face(&s, [120.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        plane_face(&s, [0.0, 80.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let top = Plane {
        origin: DVec3::new(0.0, 0.0, 40.0),
        ..Plane::XY
    };
    let drafted = crate::draft::draft(&s, &crate::draft::DraftSpec::new(sides, a, top))
        .unwrap()
        .solid;
    let corners: Vec<EdgeId> = (0..drafted.edges.len())
        .filter(|&e| {
            let ed = &drafted.edges[e];
            let (p, q) = (drafted.vertices[ed.start], drafted.vertices[ed.end]);
            matches!(ed.curve, Curve::Line(_)) && (p.z - q.z).abs() > 39.0
        })
        .collect();
    assert_eq!(corners.len(), 4);
    let part = fillet(&drafted, &corners, 8.0).unwrap().solid;
    // Horizontal sections: a rectangle W(z) × H(z), widening downwards by
    // tan a per side, less four leaning corners.
    let t = a.tan();
    let c = a.cos() / (1.0 + a.sin() * a.sin()).sqrt();
    let section = |z: f64, inset: f64, r: f64| {
        let grow = 2.0 * t * (40.0 - z) - 2.0 * inset;
        (120.0 + grow) * (80.0 + grow) - 4.0 * leaning_corner(r, c)
    };
    // Simpson is exact for the quadratic sections.
    let volume = |z0: f64, z1: f64, inset: f64, r: f64| {
        (z1 - z0) / 6.0
            * (section(z0, inset, r)
                + 4.0 * section(0.5 * (z0 + z1), inset, r)
                + section(z1, inset, r))
    };
    let outer = volume(0.0, 40.0, 0.0, 8.0);
    close(solid_properties(&part).unwrap().volume, outer, 1e-9);
    // The cavity: every face moved in by 2.5 (a side 2.5 / cos a across a
    // horizontal section), the rounds' radius 8 − 2.5.
    let cavity = volume(2.5, 37.5, 2.5 / a.cos(), 5.5);
    let r = shell(&part, &ShellSpec::new(2.5, 0.0)).unwrap();
    close(valid(&r), outer - cavity, 1e-8);
    assert_eq!(r.solid.shells.len(), 2, "an outer shell and a void");
}

// ---- faces to ignore --------------------------------------------------

/// The faces of `s` on a cylinder.
fn rounds(s: &Solid) -> Vec<FaceId> {
    (0..s.faces.len())
        .filter(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
        .collect()
}

#[test]
fn rounds_left_out_give_the_sharp_box_back() {
    let s = rounded_box(2.0);
    let r = remove_faces(&s, &rounds(&s)).unwrap();
    assert_eq!(check_solid_deep(&r.solid), Ok(()));
    assert_eq!(r.solid.faces.len(), 6);
    assert_eq!(r.faces.len(), 6);
    let v = solid_properties(&r.solid).unwrap().volume;
    close(v, 1600.0, EXACT);
}

#[test]
fn a_rounded_rim_left_out_gives_the_cylinder_back() {
    let s = cyl([0.0; 3], 10.0, 10.0);
    let rim = (0..s.edges.len())
        .find(|&e| s.edges[e].is_closed() && s.vertices[s.edges[e].start].z > 9.0)
        .unwrap();
    let s = fillet(&s, &[rim], 2.0).unwrap().solid;
    let ring: Vec<FaceId> = (0..s.faces.len())
        .filter(|&f| matches!(s.faces[f].surface, Surface::Torus(_)))
        .collect();
    let r = remove_faces(&s, &ring).unwrap();
    assert_eq!(check_solid_deep(&r.solid), Ok(()));
    let v = solid_properties(&r.solid).unwrap().volume;
    close(v, PI * 100.0 * 10.0, EXACT);
}

#[test]
fn a_round_thinner_than_the_wall_can_be_ignored() {
    // The refused case of `round_thinner_than_the_wall_is_refused`, with the
    // rounds ignored: the outside keeps them, the cavity has sharp corners.
    let s = rounded_box(1.0);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let mut spec = ShellSpec::new(1.5, 0.0).with_removed(vec![top]);
    for f in rounds(&s) {
        spec = spec.with_ignored(f);
    }
    let r = shell(&s, &spec).unwrap();
    let outer = (200.0 - (4.0 - PI)) * 8.0;
    let cavity = 17.0 * 7.0 * 6.5;
    close(valid(&r), outer - cavity, EXACT);
    for f in rounds(&s) {
        assert!(!r
            .faces
            .iter()
            .any(|x| matches!(x, ShellFace::Inner { face, .. } if *face == f)));
        assert!(r
            .faces
            .iter()
            .any(|x| matches!(x, ShellFace::Outer { face, .. } if *face == f)));
    }
}

#[test]
fn a_face_both_removed_and_ignored_is_refused() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let spec = ShellSpec::new(1.0, 0.0)
        .with_removed(vec![top])
        .with_ignored(top);
    assert!(matches!(shell(&s, &spec), Err(ShellError::BadValue(_))));
}

#[test]
fn a_face_with_a_hole_cannot_be_ignored() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let hole = cyl([10.0, 5.0, -1.0], 2.0, 10.0);
    let s = match subtract(&s, &hole).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => unreachable!(),
    };
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let e = remove_faces(&s, &[top]).unwrap_err();
    assert_eq!(e, RemoveFaceError::NotAStrip { face: top });
}
