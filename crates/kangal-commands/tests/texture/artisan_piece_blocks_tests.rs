// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that take geometry apart, put surfaces right and round edges
//! (docs/design/artisan-core.md §18), against lengths, areas and volumes
//! worked out by hand.

use super::artisan_body_blocks_tests::Blocks;
use crate::artisan_geometry::shape_of;
use glam::DVec3;
use kangal_artisan::{NodeId, Value};
use std::f64::consts::PI;

fn area(g: &Blocks, id: NodeId, port: &str) -> f64 {
    let v = g.values(id, port);
    let solid = &shape_of(&v[0]).unwrap().solid;
    crate::measure::sheet_properties(solid).unwrap().area
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

fn whole(k: i64) -> Vec<Value> {
    vec![Value::Integer(k)]
}

/// The index of the one face that looks along `d`.
fn face_toward(g: &mut Blocks, body: NodeId, d: DVec3) -> Vec<Value> {
    let id = g.add("body.faces_toward@1");
    g.wire((body, "body"), (id, "body"));
    g.set(id, "direction", vec![Value::Vector(d)]);
    g.values(id, "indices")
}

#[test]
fn copied_faces_come_apart_and_the_nearest_is_kept() {
    let mut g = Blocks::default();
    let plate = g.plate();
    // Top and bottom hang together nowhere: two pieces.
    let up = face_toward(&mut g, plate, DVec3::Z);
    let down = face_toward(&mut g, plate, -DVec3::Z);
    let both = g.add("surface.faces@1");
    g.wire((plate, "body"), (both, "geometry"));
    g.set(both, "faces", [up, down].concat());
    near(area(&g, both, "surface"), 2.0 * 6000.0);

    let apart = g.add("geometry.pieces@1");
    g.wire((both, "surface"), (apart, "geometry"));
    assert_eq!(g.values(apart, "pieces").len(), 2);

    for (furthest, z) in [(false, 10.0), (true, -10.0)] {
        let kept = g.add("geometry.near@1");
        g.wire((both, "surface"), (kept, "geometry"));
        g.set(kept, "to", vec![Value::Point(DVec3::Z * 50.0)]);
        g.option(kept, "furthest", Value::Bool(furthest));
        near(area(&g, kept, "geometry"), 6000.0);
        let v = g.values(kept, "geometry");
        let points = &shape_of(&v[0]).unwrap().solid.vertices;
        assert!(points.iter().all(|p| (p.z - z).abs() < 1e-9));
    }
}

#[test]
fn untrim_closes_the_hole_of_a_drilled_face() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let hole = g.add("solid.hole@1");
    g.wire((plate, "body"), (hole, "body"));
    g.set(hole, "places", vec![Value::Point(DVec3::Z * 10.0)]);
    g.number(hole, "diameter", 12.0);
    g.number(hole, "depth", 8.0);
    let top = face_toward(&mut g, hole, DVec3::Z);
    // The bottom of the hole looks up too: the outermost comes first.
    let copy = g.add("surface.faces@1");
    g.wire((hole, "body"), (copy, "geometry"));
    g.set(copy, "faces", vec![top[0].clone()]);
    let holed = area(&g, copy, "surface");
    assert!(holed < 6000.0 - 100.0, "{holed}");
    let closed = g.add("surface.untrim@1");
    g.wire((copy, "surface"), (closed, "geometry"));
    g.option(closed, "holes_only", Value::Bool(true));
    near(area(&g, closed, "surface"), 6000.0);
}

#[test]
fn a_cylinder_has_its_area_and_inverting_keeps_it() {
    let mut g = Blocks::default();
    let tube = g.add("surface.cylinder@1");
    g.number(tube, "radius", 5.0);
    g.number(tube, "length", 30.0);
    g.number(tube, "second", 10.0);
    near(area(&g, tube, "surface"), 2.0 * PI * 5.0 * 40.0);
    let turned = g.add("geometry.invert@1");
    g.wire((tube, "surface"), (turned, "geometry"));
    near(area(&g, turned, "geometry"), 2.0 * PI * 5.0 * 40.0);

    let line = g.add("curve.line@1");
    g.set(line, "start", vec![Value::Point(DVec3::ZERO)]);
    g.set(line, "end", vec![Value::Point(DVec3::X * 20.0)]);
    let back = g.add("geometry.invert@1");
    g.wire((line, "curve"), (back, "geometry"));
    let info = g.add("curve.analysis@1");
    g.wire((back, "geometry"), (info, "curve"));
    let start = g.values(info, "start");
    let Value::Point(p) = start[0] else {
        panic!("{start:?}")
    };
    assert!(p.distance(DVec3::X * 20.0) < 1e-9);
}

#[test]
fn a_chamfer_takes_two_lengths() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let cut = g.add("solid.chamfer@1");
    g.wire((plate, "body"), (cut, "body"));
    g.set(cut, "edges", whole(0));
    g.number(cut, "length", 2.0);
    g.number(cut, "second", 5.0);
    // One edge of the box, 100, 60 or 20 long, loses a triangle of 5 mm2.
    let gone = (120_000.0 - g.volume(cut)) / 5.0;
    let lengths = [100.0, 60.0, 20.0];
    assert!(lengths.iter().any(|l| (l - gone).abs() < 1e-6), "{gone}");
}

#[test]
fn a_fillet_over_a_face_makes_a_round_end() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let faces = [DVec3::Z, -DVec3::Z, DVec3::X].map(|d| face_toward(&mut g, plate, d));
    let round = g.add("solid.fillet_over@1");
    g.wire((plate, "body"), (round, "body"));
    for (port, f) in ["face_a", "face_b", "removed"].into_iter().zip(faces) {
        g.set(round, port, f);
    }
    // The end 20 high becomes half a cylinder of radius 10.
    near(g.volume(round), 120_000.0 - (200.0 - PI * 50.0) * 60.0);
}

#[test]
fn a_pad_of_an_open_line_is_a_wall() {
    let mut g = Blocks::default();
    let line = g.add("curve.polyline@1");
    let corners = [DVec3::ZERO, DVec3::X * 40.0, DVec3::new(40.0, 30.0, 0.0)];
    g.set(line, "points", corners.map(Value::Point).into());
    let pad = g.add("solid.pad@1");
    g.wire((line, "curve"), (pad, "profile"));
    g.number(pad, "length", 10.0);
    g.number(pad, "wall_left", 1.0);
    g.number(pad, "wall_right", 1.0);
    // At a sharp corner the outside gains what the inside loses.
    near(g.volume(pad), (40.0 + 30.0) * 2.0 * 10.0);
}
