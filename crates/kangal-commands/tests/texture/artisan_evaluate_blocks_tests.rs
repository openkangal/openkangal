// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks that read places and meetings, and the text block
//! (docs/design/artisan-core.md §18).

use super::artisan_body_blocks_tests::Blocks;
use crate::artisan_geometry::shape_of;
use glam::DVec3;
use kangal_artisan::{NodeId, Value};
use std::f64::consts::{FRAC_PI_2, PI};

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

fn at(x: f64, y: f64, z: f64) -> Value {
    Value::Point(DVec3::new(x, y, z))
}

fn number(g: &Blocks, id: NodeId, port: &str) -> f64 {
    g.values(id, port)[0].as_number().unwrap()
}

fn point(g: &Blocks, id: NodeId, port: &str) -> DVec3 {
    match g.values(id, port)[0] {
        Value::Point(p) | Value::Vector(p) => p,
        ref v => panic!("{v}"),
    }
}

fn close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} is not {b}");
}

#[test]
fn a_cylinder_is_read_and_a_part_of_it_taken() {
    let mut g = Blocks::default();
    let tube = g.add("surface.cylinder@1");
    g.number(tube, "radius", 10.0);
    g.number(tube, "length", 40.0);
    let read = g.add("surface.evaluate@1");
    g.wire((tube, "surface"), (read, "geometry"));
    let p = point(&g, read, "point");
    near(p.truncate().length(), 10.0);
    near(p.z, 20.0);
    assert_eq!(g.values(read, "inside"), vec![Value::Bool(true)]);
    let bends = [number(&g, read, "least"), number(&g, read, "most")];
    near(bends[0].abs().max(bends[1].abs()), 0.1);
    near(bends[0].abs().min(bends[1].abs()), 0.0);

    let part = g.add("surface.part@1");
    g.wire((tube, "surface"), (part, "geometry"));
    let v = g.values(part, "surface");
    let solid = &shape_of(&v[0]).unwrap().solid;
    let area = crate::measure::sheet_properties(solid).unwrap().area;
    near(area, PI * 10.0 * 20.0);
}

#[test]
fn the_nearest_place_of_a_surface_and_of_a_curve() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let on = g.add("surface.closest@1");
    g.wire((plate, "body"), (on, "geometry"));
    g.set(on, "point", vec![at(20.0, 5.0, 25.0)]);
    close(point(&g, on, "point"), DVec3::new(20.0, 5.0, 10.0));
    close(point(&g, on, "normal"), DVec3::Z);
    near(number(&g, on, "distance"), 15.0);

    let circle = g.add("curve.circle@1");
    g.number(circle, "radius", 5.0);
    let near_to = g.add("curve.closest@1");
    g.wire((circle, "curve"), (near_to, "curve"));
    g.set(near_to, "point", vec![at(0.0, 9.0, 0.0)]);
    close(point(&g, near_to, "point"), DVec3::Y * 5.0);
    near(number(&g, near_to, "position"), 0.25);
    near(number(&g, near_to, "curvature"), 0.2);
}

#[test]
fn corners_and_control_points_of_a_rectangle() {
    let mut g = Blocks::default();
    let outline = g.add("curve.rectangle@1");
    let corners = g.add("curve.corners@1");
    g.wire((outline, "curve"), (corners, "curve"));
    assert_eq!(g.values(corners, "points").len(), 4);
    for a in g.values(corners, "angles") {
        near(a.as_number().unwrap(), FRAC_PI_2);
    }
    let net = g.add("curve.points@1");
    g.wire((outline, "curve"), (net, "curve"));
    assert_eq!(
        g.values(net, "points").len(),
        8,
        "four lines, two ends each"
    );
    assert_eq!(g.values(net, "degrees"), vec![Value::Integer(1); 4]);
}

#[test]
fn a_flat_net_gives_a_flat_surface() {
    let mut g = Blocks::default();
    let made = g.add("surface.of_points@1");
    let net = (0..4).flat_map(|i| (0..5).map(move |j| at(f64::from(i), f64::from(j), 0.0)));
    g.set(made, "points", net.collect());
    g.set(made, "row", vec![Value::Integer(5)]);
    let v = g.values(made, "surface");
    let solid = &shape_of(&v[0]).unwrap().solid;
    near(crate::measure::sheet_properties(solid).unwrap().area, 12.0);
}

#[test]
fn points_are_scattered_in_a_body_and_on_its_skin() {
    for skin in [false, true] {
        let mut g = Blocks::default();
        let plate = g.plate();
        let points = g.add("geometry.scatter@1");
        g.wire((plate, "body"), (points, "geometry"));
        g.option(points, "on_surface", Value::Bool(skin));
        let made = g.values(points, "points");
        assert_eq!(made.len(), 20);
        assert_eq!(made, g.values(points, "points"), "one seed, one result");
        for v in &made {
            let Value::Point(p) = v else { panic!("{v}") };
            let out = p.abs() - DVec3::new(50.0, 30.0, 10.0);
            assert!(out.max_element() < 1e-9, "{p}");
            assert_eq!(out.max_element() > -1e-9, skin, "{p}");
        }
        if !skin {
            let inside = g.add("body.contains@1");
            g.wire((plate, "body"), (inside, "body"));
            g.set(inside, "points", vec![made[0].clone(), at(0.0, 0.0, 11.0)]);
            let said = [true, false].map(Value::Bool).to_vec();
            assert_eq!(g.values(inside, "inside"), said);
        }
    }
}

#[test]
fn planes_meet_in_a_line() {
    let mut g = Blocks::default();
    let line = g.add("intersect.planes@1");
    // The standing plane 7 mm along y.
    let standing = kangal_artisan::Plane {
        origin: DVec3::new(3.0, 7.0, 5.0),
        x: DVec3::X,
        y: DVec3::Z,
    };
    g.set(line, "b", vec![Value::Plane(standing)]);
    let p = point(&g, line, "point");
    near(p.y, 7.0);
    near(p.z, 0.0);
    near(point(&g, line, "direction").x.abs(), 1.0);
    near(number(&g, line, "angle"), FRAC_PI_2);
}

#[test]
fn bodies_clash_touch_or_are_clear() {
    // A cube of 20 beside the plate, its near side at x = 50 + gap.
    for (gap, state) in [(-5.0, "clash"), (0.0, "contact"), (3.0, "clear")] {
        let mut g = Blocks::default();
        let plate = g.plate();
        let cube = g.add("solid.box@1");
        for port in ["x", "y", "z"] {
            g.number(cube, port, 20.0);
        }
        let moved = g.add("transform.move@1");
        g.wire((cube, "body"), (moved, "geometry"));
        let by = DVec3::X * (60.0 + gap);
        g.set(moved, "vector", vec![Value::Vector(by)]);
        let read = g.add("body.clash@1");
        g.wire((plate, "body"), (read, "a"));
        g.wire((moved, "geometry"), (read, "b"));
        assert_eq!(g.values(read, "state"), vec![Value::Text(state.into())]);
        near(number(&g, read, "volume"), (-gap).max(0.0) * 400.0);
        near(number(&g, read, "distance"), gap.max(0.0));
    }
}

#[test]
fn a_plate_is_cut_into_four() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let cut = g.add("solid.pieces@1");
    g.wire((plate, "body"), (cut, "body"));
    let standing = |x: DVec3| {
        Value::Plane(kangal_artisan::Plane {
            origin: DVec3::ZERO,
            x,
            y: DVec3::Z,
        })
    };
    g.set(cut, "tools", vec![standing(DVec3::X), standing(DVec3::Y)]);
    let pieces = g.values(cut, "bodies");
    assert_eq!(pieces.len(), 4);
    for p in &pieces {
        let solid = &shape_of(p).unwrap().solid;
        let volume = crate::measure::solid_properties(solid).unwrap().volume;
        near(volume, 100.0 * 60.0 * 20.0 / 4.0);
    }
}

#[test]
fn text_is_written_and_raised() {
    let mut g = Blocks::default();
    let text = g.add("curve.text@1");
    g.set(text, "text", vec![Value::Text("HI".into())]);
    g.option(text, "align", Value::Text("middle".into()));
    let width = number(&g, text, "width");
    assert!(width > 5.0 && width < 20.0, "{width}");
    let raised = g.add("solid.extrude@1");
    g.wire((text, "curve"), (raised, "profile"));
    g.number(raised, "height", 2.0);
    let v = g.values(raised, "body");
    let solid = &shape_of(&v[0]).unwrap().solid;
    assert_eq!(solid.lumps.len(), 2, "one for each letter");
    let (lo, hi) = solid
        .vertices
        .iter()
        .fold((DVec3::MAX, DVec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    near(hi.y - lo.y, 10.0);
    assert!(lo.x < 0.0 && hi.x > 0.0);
}

#[test]
fn a_table_becomes_points_and_a_curve_to_raise() {
    let mut g = Blocks::default();
    let table = g.add("curve.table@1");
    let text = "station;height\n0;0\n4;0\n4;3\n0;3";
    g.set(table, "table", vec![Value::Text(text.into())]);
    g.set(table, "closed", vec![Value::Bool(true)]);
    g.option(table, "way", Value::Text("lines".into()));
    g.option(table, "unit", Value::Text("cm".into()));
    assert_eq!(g.values(table, "points").len(), 4);
    let raised = g.add("solid.extrude@1");
    g.wire((table, "curve"), (raised, "profile"));
    g.number(raised, "height", 2.0);
    let v = g.values(raised, "body");
    let solid = &shape_of(&v[0]).unwrap().solid;
    let volume = crate::measure::solid_properties(solid).unwrap().volume;
    near(volume, 40.0 * 30.0 * 2.0);
}
