// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges of sheets rounded, against areas worked out by hand.

use super::*;
use crate::body::{extract_faces, extrude_sheet};
use crate::check::check_sheet;
use crate::geom::Plane;
use crate::measure::sheet_properties;
use crate::profile::{Path, Seg};
use glam::DVec2;
use std::f64::consts::PI;

fn area(s: &Solid) -> f64 {
    sheet_properties(s).unwrap().area
}

/// The edges of `s` that run through `points`.
fn through(s: &Solid, points: &[DVec3]) -> Vec<EdgeId> {
    (points.iter())
        .map(|&p| {
            (0..s.edges.len())
                .find(|&e| {
                    let edge = &s.edges[e];
                    let t = edge.curve.project_in(p, edge.t0, edge.t1);
                    edge.eval(t).distance(p) < 1e-6
                })
                .unwrap()
        })
        .collect()
}

/// A folded strip: the line through `points`, `wide` along z.
fn folded(points: &[[f64; 2]], wide: f64) -> Solid {
    let path = Path {
        points: points.iter().map(|&p| DVec2::from(p)).collect(),
        segs: vec![Seg::Line; points.len() - 1],
        src: (0..points.len() - 1).collect(),
        closed: false,
    };
    let sheet = extrude_sheet(&Plane::XY, &[path], DVec3::Z, 0.0, wide);
    sheet.unwrap().0
}

/// A box 100 x 60 x 40 as a skin, without the faces that hold a point of
/// `gone`.
fn skin_of_box(gone: &[DVec3]) -> Solid {
    let solid = crate::testing::bx([0.0; 3], [100.0, 60.0, 40.0]);
    let away = |f: usize| {
        let face = &solid.faces[f];
        gone.iter().any(|&p| face.surface.distance(p) < 1e-6)
    };
    let keep: Vec<FaceId> = (0..solid.faces.len()).filter(|&f| !away(f)).collect();
    extract_faces(&solid, &keep).unwrap().sheet
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5 * b, "{a} for {b}");
}

#[test]
fn a_box_without_a_lid_is_rounded_on_all_its_edges() {
    let skin = skin_of_box(&[DVec3::new(50.0, 30.0, 40.0)]);
    near(area(&skin), 18800.0);
    let inner: Vec<EdgeId> = (0..skin.edges.len())
        .filter(|e| !skin.free_edges().contains(e))
        .collect();
    assert_eq!(inner.len(), 8);
    for turned in [false, true] {
        let mut skin = skin.clone();
        if turned {
            skin.invert_faces();
        }
        let made = fillet_spec(&skin, &inner, &FilletSpec::new(5.0)).unwrap();
        check_sheet(&made.solid).unwrap();
        near(area(&made.solid), 17755.751919);
        // Five faces, eight rounds, four corners; the rim in eight pieces.
        assert_eq!(made.solid.faces.len(), 17);
        assert_eq!(made.solid.free_edges().len(), 8);
    }
}

#[test]
fn a_fold_is_rounded_to_its_border() {
    let fold = folded(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]], 50.0);
    let edge = through(&fold, &[DVec3::new(40.0, 0.0, 25.0)]);
    let made = fillet_spec(&fold, &edge, &FilletSpec::new(6.0)).unwrap();
    check_sheet(&made.solid).unwrap();
    assert_eq!(made.solid.faces.len(), 3);
    assert_eq!(made.faces.len(), 3);
    // Two borders along the strip, three at each end.
    assert_eq!(made.solid.free_edges().len(), 8);
    near(area(&made.solid), 50.0 * (34.0 + 24.0 + 0.5 * PI * 6.0));
}

/// Both folds end on the middle face's borders, which are parted for a while.
#[test]
fn folds_to_both_sides_are_rounded_together() {
    let zed = folded(&[[0.0, 0.0], [30.0, 0.0], [30.0, 40.0], [60.0, 40.0]], 20.0);
    let edges = through(
        &zed,
        &[DVec3::new(30.0, 0.0, 10.0), DVec3::new(30.0, 40.0, 10.0)],
    );
    let made = fillet_spec(&zed, &edges, &FilletSpec::new(5.0)).unwrap();
    check_sheet(&made.solid).unwrap();
    assert_eq!(made.solid.faces.len(), 5);
    assert_eq!(made.solid.free_edges().len(), 12);
    assert_eq!(made.edges, edges);
    near(area(&made.solid), 20.0 * (25.0 + 30.0 + 25.0 + PI * 5.0));
}

/// A floor and two walls: three rounds and the corner between them, two of
/// their ends on borders that go round a corner themselves.
#[test]
fn a_corner_of_three_faces_is_closed() {
    let corner = skin_of_box(&[
        DVec3::new(50.0, 30.0, 40.0),
        DVec3::new(100.0, 30.0, 20.0),
        DVec3::new(50.0, 60.0, 20.0),
    ]);
    let edges = through(
        &corner,
        &[
            DVec3::new(50.0, 0.0, 0.0),
            DVec3::new(0.0, 30.0, 0.0),
            DVec3::new(0.0, 0.0, 20.0),
        ],
    );
    let made = fillet_spec(&corner, &edges, &FilletSpec::new(5.0)).unwrap();
    check_sheet(&made.solid).unwrap();
    assert_eq!(made.solid.faces.len(), 7);
    let sharp = 100.0 * 60.0 + 100.0 * 40.0 + 60.0 * 40.0;
    assert!(area(&made.solid) < sharp && area(&made.solid) > sharp - 500.0);
}

#[test]
fn a_border_edge_is_refused() {
    let fold = folded(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]], 50.0);
    let edge = through(&fold, &[DVec3::new(20.0, 0.0, 0.0)]);
    let made = fillet_spec(&fold, &edge, &FilletSpec::new(6.0));
    assert!(matches!(made, Err(FilletError::Unsupported { .. })));
}
