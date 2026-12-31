// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thickness tests (docs/design/thickness.md §5): volumes against hand
//! values.

use super::*;
use crate::boolean::{subtract, unite};
use crate::brep::EdgeId;
use crate::check::check_solid_deep;
use crate::curve::Curve;
use crate::fillet::fillet;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::surface::Surface;
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use glam::DVec3;
use std::f64::consts::PI;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    make_box(&at(o[0], o[1], o[2]), d[0], d[1], d[2]).unwrap()
}

fn cyl(o: [f64; 3], r: f64, h: f64) -> Solid {
    make_cylinder(&at(o[0], o[1], o[2]), r, h).unwrap()
}

/// The planar face with outward normal `n` through `p`.
fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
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

/// The first face on a cylinder.
fn cylinder_face(s: &Solid) -> FaceId {
    (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
        .expect("no cylinder face")
}

/// The straight edge from `a` to `b` (either direction).
fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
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

/// Every property a thickened solid must have; returns its exact volume.
fn valid(input: &Solid, r: &Thickened) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert_eq!(s.faces.len(), input.faces.len(), "same topology");
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 64));
    solid_properties(s).expect("measurable").volume
}

fn close(a: f64, b: f64, rel: f64) {
    assert!(
        (a - b).abs() <= rel * b.abs().max(1.0),
        "{a} != {b} (rel {})",
        (a - b).abs() / b.abs()
    );
}

const EXACT: f64 = 1e-9;

#[test]
fn top_of_a_block_adds_and_removes_material() {
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let r = thickness(&s, &ThicknessSpec::new().with_face(top, 2.0)).unwrap();
    close(valid(&s, &r), 2000.0, EXACT);
    assert!(r.faces[top].moved);
    assert_eq!(r.faces.iter().filter(|f| f.moved).count(), 1);
    let r = thickness(&s, &ThicknessSpec::new().with_face(top, -3.0)).unwrap();
    close(valid(&s, &r), 1000.0, EXACT);
}

#[test]
fn faces_with_their_own_thicknesses() {
    // The top in by 2, one end out by 1, the other end out by 0.5.
    let s = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let right = plane_face(&s, [20.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let left = plane_face(&s, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    let spec = ThicknessSpec::new()
        .with_face(top, -2.0)
        .with_face(right, 1.0)
        .with_face(left, 0.5);
    let r = thickness(&s, &spec).unwrap();
    close(valid(&s, &r), 21.5 * 10.0 * 6.0, EXACT);
}

#[test]
fn bracket_leg_thickened_at_the_concave_edge() {
    // An L bracket: the upright's inner face moves into the L by 2; the
    // base's top is trimmed to meet it.
    let a = bx([0.0; 3], [20.0, 10.0, 4.0]);
    let b = bx([0.0; 3], [4.0, 10.0, 20.0]);
    let s = unite(&a, &b).unwrap().solid().unwrap().clone();
    let inner = plane_face(&s, [4.0, 0.0, 10.0], [1.0, 0.0, 0.0]);
    let r = thickness(&s, &ThicknessSpec::new().with_face(inner, 2.0)).unwrap();
    close(valid(&s, &r), 800.0 + 6.0 * 10.0 * 16.0, EXACT);
    // And the base thinned from below while the upright grows outward.
    let bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let back = plane_face(&s, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    let spec = ThicknessSpec::new()
        .with_face(bottom, -1.0)
        .with_face(back, 1.5);
    let r = thickness(&s, &spec).unwrap();
    close(valid(&s, &r), 21.5 * 10.0 * 3.0 + 5.5 * 10.0 * 16.0, EXACT);
}

#[test]
fn hole_and_cylinder_faces() {
    // A block with a through hole: the hole's face thickened by 1 gives a
    // hole of radius 2; the outside of a disc thickened gives a bigger one.
    let b = bx([0.0; 3], [30.0, 20.0, 10.0]);
    let h = cyl([15.0, 10.0, -1.0], 3.0, 12.0);
    let s = subtract(&b, &h).unwrap().solid().unwrap().clone();
    let hole = cylinder_face(&s);
    let r = thickness(&s, &ThicknessSpec::new().with_face(hole, 1.0)).unwrap();
    close(valid(&s, &r), 6000.0 - PI * 4.0 * 10.0, EXACT);
    let r = thickness(&s, &ThicknessSpec::new().with_face(hole, -2.0)).unwrap();
    close(valid(&s, &r), 6000.0 - PI * 25.0 * 10.0, EXACT);
    // A hole closed by its thickness is refused.
    let e = thickness(&s, &ThicknessSpec::new().with_face(hole, 3.0)).unwrap_err();
    assert!(
        matches!(e, ThicknessError::Curvature { face, radius } if face == hole
            && (radius - 3.0).abs() < 1e-9),
        "{e:?}"
    );
    let d = cyl([0.0; 3], 5.0, 10.0);
    let side = cylinder_face(&d);
    let r = thickness(&d, &ThicknessSpec::new().with_face(side, 1.0)).unwrap();
    close(valid(&d, &r), PI * 36.0 * 10.0, EXACT);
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
fn rounded_walls_thickened_together() {
    // Every side face and round out by 1: the rounds grow to radius 4.
    let s = rounded_box(3.0);
    let top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let mut spec = ThicknessSpec::new();
    for f in (0..s.faces.len()).filter(|&f| f != top && f != bottom) {
        spec = spec.with_face(f, 1.0);
    }
    let r = thickness(&s, &spec).unwrap();
    let area = |w: f64, d: f64, r: f64| w * d - (4.0 - PI) * r * r;
    close(valid(&s, &r), area(22.0, 12.0, 4.0) * 8.0, EXACT);
}

#[test]
fn a_side_between_rounds_moves_alone_between_steps() {
    let s = rounded_box(3.0);
    let v0 = solid_properties(&s).unwrap().volume;
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    for t in [1.5, -1.5] {
        let r = thickness(&s, &ThicknessSpec::new().with_face(front, t)).unwrap();
        assert_eq!(check_solid_deep(&r.solid), Ok(()));
        assert_watertight(&tessellate_with(&r.solid, 64));
        let steps: Vec<FaceId> = r.faces.iter().filter(|f| f.step).map(|f| f.face).collect();
        assert_eq!(steps.len(), 2);
        // The side is 14 wide between its rounds and 8 high.
        let v = solid_properties(&r.solid).unwrap().volume;
        close(v, v0 + 14.0 * 8.0 * t, EXACT);
    }
}

#[test]
fn refusals() {
    let s = rounded_box(3.0);
    // A negative thickness larger than the part.
    let b = bx([0.0; 3], [20.0, 10.0, 8.0]);
    let top = plane_face(&b, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let e = thickness(&b, &ThicknessSpec::new().with_face(top, -9.0)).unwrap_err();
    assert!(matches!(e, ThicknessError::DoesNotFit { .. }), "{e:?}");
    // Convex rounds thinner than the negative thickness of the walls.
    let s_top = plane_face(&s, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0]);
    let s_bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let mut spec = ThicknessSpec::new();
    for f in (0..s.faces.len()).filter(|&f| f != s_top && f != s_bottom) {
        spec = spec.with_face(f, -3.5);
    }
    let e = thickness(&s, &spec).unwrap_err();
    assert!(
        matches!(e, ThicknessError::Curvature { radius, .. } if (radius - 3.0).abs() < 1e-9),
        "{e:?}"
    );
    // Bad requests.
    assert_eq!(
        thickness(&b, &ThicknessSpec::new()),
        Err(ThicknessError::NoFaces)
    );
    assert!(matches!(
        thickness(&b, &ThicknessSpec::new().with_face(top, 0.0)),
        Err(ThicknessError::BadValue(_))
    ));
    assert_eq!(
        thickness(&b, &ThicknessSpec::new().with_face(99, 1.0)),
        Err(ThicknessError::UnknownFace(99))
    );
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn free_form_top_thickened_and_thinned() {
    use crate::shell::tests::{offset_height, simpson2};
    let block = crate::testing::sample_block();
    let top = 5;
    for t in [1.5, -1.0] {
        let r = thickness(&block, &ThicknessSpec::new().with_face(top, t)).unwrap();
        assert!(r.faces[top].moved);
        assert!(matches!(r.solid.faces[top].surface, Surface::Bspline(_)));
        // The block under the exact offset of its top.
        let h = |x: f64, y: f64| offset_height(&block, top, t, x, y);
        close(
            valid(&block, &r),
            simpson2(&h, [0.0, 20.0], [0.0, 16.0], 80),
            1e-7,
        );
    }
}

#[test]
fn a_round_between_faces_that_move_apart_is_ignored() {
    let s = bx([0.0; 3], [40.0, 30.0, 20.0]);
    let e = edge(&s, [0.0, 0.0, 20.0], [40.0, 0.0, 20.0]);
    let s = fillet(&s, &[e], 3.0).unwrap().solid;
    let top = plane_face(&s, [0.0, 10.0, 20.0], [0.0, 0.0, 1.0]);
    let round = cylinder_face(&s);
    let spec = ThicknessSpec::new().with_face(top, 4.0).with_ignored(round);
    let t = thickness(&s, &spec).unwrap();
    assert_eq!(check_solid_deep(&t.solid), Ok(()));
    let v = solid_properties(&t.solid).unwrap().volume;
    assert!((v - 40.0 * 30.0 * 24.0).abs() < 1e-6, "{v}");
    assert_eq!(t.faces.len(), 6);
    assert!(t.faces.iter().all(|f| f.face != round && !f.step));
    assert!(t.faces.iter().any(|f| f.face == top && f.moved));
    // Nothing else to move.
    let only = ThicknessSpec::new()
        .with_face(round, 1.0)
        .with_ignored(round);
    assert_eq!(thickness(&s, &only), Err(ThicknessError::NoFaces));
}
