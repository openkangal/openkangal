// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section shapes and the width on whole parts: a housing with drafted
//! walls and a drafted boss, a bottle with a spline shoulder, a body with a
//! spline outline and a free-form top (docs/design/fillet-options.md §2).

use super::super::tests::*;
use super::super::*;
use super::tests::{curvature_gap, shaped};
use crate::boolean::unite;
use crate::draft::{draft, DraftSpec};
use crate::geom::{Frame, Plane};
use crate::primitive::make_cone;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use glam::DVec2;
use std::f64::consts::PI;

/// The edges for which `at` holds at five places along them.
fn along(s: &Solid, at: impl Fn(DVec3) -> bool) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let e = &s.edges[e];
            (0..5).all(|k| at(e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0)))
        })
        .collect()
}

/// Every shape on `edges`; what each takes away (or fills), and none of
/// them more than the sharp edge has: a conic nearer the sharp edge changes
/// less.
fn shapes_on(s: &Solid, edges: &[EdgeId], r: f64) {
    let whole = integrated(s);
    let change = |shape| {
        let f =
            fillet_spec(s, edges, &shaped(r, shape)).unwrap_or_else(|e| panic!("{shape:?}: {e}"));
        let v = (exact(s, &f) - whole).abs();
        if let SectionShape::Curvature(_) = shape {
            let gap = curvature_gap(&f);
            // The leaning corners of drafted walls are met halfway.
            assert!(gap < 5e-3 / r, "{gap}");
        }
        v
    };
    let round = change(SectionShape::Circular);
    let flat = change(SectionShape::Conic(0.35));
    let sharp = change(SectionShape::Conic(0.7));
    let curved = change(SectionShape::Curvature(0.6));
    assert!(flat > sharp && round > sharp, "{flat} {round} {sharp}");
    assert!(curved > 0.0 && curved < flat, "{curved} {flat}");
}

#[test]
fn a_drafted_housing_with_a_boss() {
    // Walls 60 x 40 x 20, drafted by 5 degrees, with rounded corners.
    let s = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let walls: Vec<FaceId> = (0..6)
        .filter(|&f| s.faces[f].plane().unwrap().normal().z.abs() < 0.5)
        .collect();
    let s = draft(&s, &DraftSpec::new(walls, 5f64.to_radians(), Plane::XY))
        .unwrap()
        .solid;
    let upright: Vec<EdgeId> = (0..s.edges.len())
        .filter(|&e| {
            let e = &s.edges[e];
            (e.eval(e.t0).z - e.eval(e.t1).z).abs() > 10.0
        })
        .collect();
    let s = fillet(&s, &upright, 7.0).unwrap().solid;
    let boss = Frame {
        origin: DVec3::new(30.0, 20.0, 18.0),
        ..Frame::WORLD
    };
    let boss = make_cone(&boss, 8.0, 7.0, 14.0).unwrap();
    let s = solid_of(unite(&s, &boss));

    let top = along(&s, |p| {
        (p.z - 20.0).abs() < 1e-6 && (p - DVec3::new(30.0, 20.0, 20.0)).length() > 10.0
    });
    assert_eq!(top.len(), 8);
    shapes_on(&s, &top[..1], 2.5);
    let foot = along(&s, |p| {
        (p.z - 20.0).abs() < 1e-6 && (p - DVec3::new(30.0, 20.0, 20.0)).length() < 10.0
    });
    shapes_on(&s, &foot, 2.5);
}

#[test]
fn a_bottle_with_a_spline_shoulder() {
    // Half the section, turned about x = 0: a straight side, a shoulder
    // that leaves it at an angle, and a neck.
    let shoulder = Curve2::Spline {
        points: [(30.0, 80.0), (26.0, 95.0), (14.0, 104.0), (12.0, 112.0)]
            .map(|(x, y)| DVec2::new(x, y))
            .to_vec(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let half = [
        seg((0.0, 0.0), (30.0, 0.0)),
        seg((30.0, 0.0), (30.0, 80.0)),
        shoulder,
        seg((12.0, 112.0), (16.0, 112.0)),
        seg((16.0, 112.0), (16.0, 125.0)),
        seg((16.0, 125.0), (0.0, 125.0)),
        seg((0.0, 125.0), (0.0, 0.0)),
    ];
    let half = regions(&find_loops(&half, 1e-6));
    let turned = revolve(&Plane::XY, &half, DVec2::ZERO, DVec2::Y, 2.0 * PI);
    let s = turned.unwrap().0;
    assert_eq!(check_solid(&s), Ok(()));
    let ring = |r: f64, y: f64| {
        along(&s, |p| {
            (p.y - y).abs() < 1e-6 && (p.x.hypot(p.z) - r).abs() < 1e-6
        })
    };
    // The foot, and the hollow edge where the neck's collar stands out.
    shapes_on(&s, &ring(30.0, 0.0)[..1], 5.0);
    shapes_on(&s, &ring(12.0, 112.0)[..1], 1.5);
}

#[test]
fn an_egg_with_a_free_form_top() {
    let s = tests_freeform::egg();
    let r = 0.5 * tests_freeform::tightest();
    for top in [false, true] {
        shapes_on(&s, &[tests_freeform::rim(&s, top)], r);
    }
    // As wide everywhere, though the top meets the wall at other angles.
    let spec = FilletSpec {
        size: FilletSize::Width(r),
        ..FilletSpec::new(1.0)
    };
    let f = fillet_spec(&s, &[tests_freeform::rim(&s, true)], &spec).unwrap();
    assert!(exact(&s, &f) < integrated(&s));
}
