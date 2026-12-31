// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform's Flow onto a curve (docs/design/surface-options.md §20), driven
//! through the session like a user.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::PI;

const FLOW: usize = 6;

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

/// The arc of `radius` about the origin from 0 to `turn`.
fn arc(radius: f64, turn: f64) -> SketchEntity {
    SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(radius, 0.0),
        end: v(radius * turn.cos(), radius * turn.sin()),
    }
}

/// A wall 60 long and 10 high, standing on a line, set onto half a circle:
/// a half tube of the circle's radius.
#[test]
fn a_strip_flows_onto_a_circle() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 80.0), v(60.0, 80.0)]);
    let strip = wall(&mut s, "xy plane", &line, 10.0);
    let half = sketch_on(&mut s, "xy plane", &[arc(30.0, PI)]);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(FLOW));
    s.click(strip, false);
    s.click(half, false);
    let made = ok(&mut s);
    let radii = |s: &Session| -> Vec<f64> {
        let v = &sheet(s, made).vertices;
        v.iter().map(|p| p.truncate().length()).collect()
    };
    println!("area {}, radii {:?}", area(&s, made), radii(&s));
    // Lengths are kept: 600 of area, 60 of the 94.2 of the half circle.
    assert!((area(&s, made) - 600.0).abs() < 1e-3);
    assert!(radii(&s).iter().all(|r| (r - 30.0).abs() < 1e-5));
    round_trip(&mut s, made);
    // Spread over the whole curve.
    s.activate(made);
    s.set_field("f_deform_stretch", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert!(
        (area(&s, made) - 300.0 * PI).abs() < 1e-3,
        "{}",
        area(&s, made)
    );
}

/// A wall 2 outside an arc of 40, taken from that arc to one of 60: it
/// stands 2 outside the new one.
#[test]
fn a_wall_goes_from_one_arc_to_another() {
    let mut s = Session::new();
    let skin = wall(&mut s, "xy plane", &[arc(42.0, 1.0)], 10.0);
    let from = sketch_on(&mut s, "xy plane", &[arc(40.0, 1.0)]);
    let onto = sketch_on(&mut s, "xy plane", &[arc(60.0, 1.0)]);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(FLOW));
    s.click(skin, false);
    s.click(onto, false);
    into_box(&mut s, "f_deform_base");
    s.click(from, false);
    let made = ok(&mut s);
    let radii: Vec<f64> = (sheet(&s, made).vertices.iter())
        .map(|p| p.truncate().length())
        .collect();
    println!("radii {radii:?}");
    assert!(radii.iter().all(|r| (r - 62.0).abs() < 1e-5), "{radii:?}");
}

/// A line running into an arc jumps in its curvature: said in words.
#[test]
fn a_curve_with_a_jump_of_curvature_is_refused() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 80.0), v(60.0, 80.0)]);
    let strip = wall(&mut s, "xy plane", &line, 10.0);
    let hook = [
        SketchEntity::Line {
            a: v(30.0, -40.0),
            b: v(30.0, 0.0),
        },
        arc(30.0, 1.0),
    ];
    let hook = sketch_on(&mut s, "xy plane", &hook);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(FLOW));
    s.click(strip, false);
    s.click(hook, false);
    refused(&mut s, "err_deform_flow_smooth");
}

/// Half a tube of radius 30 and 10 high, twice as wide along X: half an
/// oval one of 60 by 30, whose arc is 60 E(3/4) = 72.66338 to each side.
#[test]
fn half_a_tube_becomes_an_oval_one() {
    let mut s = Session::new();
    let tube = wall(&mut s, "xy plane", &[arc(30.0, PI)], 10.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(7));
    s.click(tube, false);
    s.set_field("f_deform_x", FieldValue::Number(-1.0));
    refused(&mut s, "err_deform_value");
    s.set_field("f_deform_x", FieldValue::Number(2.0));
    let made = ok(&mut s);
    println!("area {}", area(&s, made));
    assert!((area(&s, made) - 2.0 * 72.66338 * 10.0).abs() < 0.05);
    let corners = &sheet(&s, made).vertices;
    assert!(corners.iter().all(|p| (p.x.abs() - 60.0).abs() < 1e-5));
    round_trip(&mut s, made);
}

/// Flow onto a surface.
const LAID: usize = 8;

/// A plate of 20 by 10 spread over half a tube of radius 30 and 40 long:
/// it covers it, its longer side round the tube.
#[test]
fn a_plate_is_laid_on_a_tube() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 80.0), v(20.0, 80.0)]);
    let plate = wall(&mut s, "xy plane", &line, 10.0);
    let tube = wall(&mut s, "xy plane", &[arc(30.0, PI)], 40.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(LAID));
    s.click(plate, false);
    s.click(tube, false);
    let made = ok(&mut s);
    println!("area {}", area(&s, made));
    assert!((area(&s, made) - 30.0 * PI * 40.0).abs() < 1e-2);
    for p in &sheet(&s, made).vertices {
        assert!((p.truncate().length() - 30.0).abs() < 1e-5, "{p}");
    }
    round_trip(&mut s, made);
}

/// A skin 2 over a wall of radius 40 taken to one of 60 stands 2 over it.
/// A longer one reaches past the wall and is refused.
#[test]
fn a_skin_goes_from_one_face_to_another() {
    let mut s = Session::new();
    let from = wall(&mut s, "xy plane", &[arc(40.0, 1.0)], 10.0);
    let onto = wall(&mut s, "xy plane", &[arc(60.0, 1.0)], 10.0);
    let skin = wall(&mut s, "xy plane", &[arc(42.0, 1.0)], 10.0);
    let long = wall(&mut s, "xy plane", &[arc(42.0, 1.2)], 10.0);
    let lay = |s: &mut Session, element: FeatureId| {
        s.click_empty();
        assert!(s.run("gsd_deform"));
        s.set_field("f_deform_kind", choice(LAID));
        s.click(element, false);
        s.click(onto, false);
        into_box(s, "f_deform_base_face");
        s.click(from, false);
    };
    lay(&mut s, skin);
    let made = ok(&mut s);
    for p in &sheet(&s, made).vertices {
        assert!((p.truncate().length() - 62.0).abs() < 1e-5, "{p}");
    }
    lay(&mut s, long);
    refused(&mut s, "err_deform_beside");
}

/// A flat sheet of 40 by 20 in a cage. The middle point of its box pulled 8
/// along Y lifts its middle by an eighth of that, 1 (the point weighs a half
/// along each side), and leaves its corners; a
/// corner column pulled along takes the sheet's corner with it.
#[test]
fn a_sheet_follows_its_cage() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    let flat = wall(&mut s, "xy plane", &line, 20.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(9));
    s.click(flat, false);
    let points = s.overlay().handles;
    assert_eq!(points.len(), 27);
    assert!((points[26] - p3(40.0, 0.0, 20.0)).length() < 1e-9);
    s.click_handle(13);
    s.set_field("f_deform_cage_y", FieldValue::Length(8.0));
    let made = ok(&mut s);
    let highest = |s: &Session| {
        let mesh = kangal_kernel::tess::tessellate(sheet(s, made));
        let places = mesh.tris.iter().flat_map(|t| t.p);
        places.map(|p| p.y).fold(f64::MIN, f64::max)
    };
    println!("the middle at {}", highest(&s));
    assert!((highest(&s) - 1.0).abs() < 0.02);
    assert!(sheet(&s, made).vertices.iter().all(|p| p.y.abs() < 1e-6));
    round_trip(&mut s, made);
    // All three points of the column over a corner by 5: the corner too.
    s.activate(made);
    for n in [1, 4, 7] {
        s.set_field(
            "f_deform_cage_point",
            FieldValue::Integer {
                value: n,
                min: 1,
                max: 27,
            },
        );
        s.set_field("f_deform_cage_x", FieldValue::Length(-5.0));
    }
    s.ok();
    assert_eq!(s.error, None);
    let far = sheet(&s, made).vertices.iter().map(|p| p.x);
    let far = far.fold(f64::MAX, f64::min);
    assert!((far + 5.0).abs() < 1e-5, "{far}");
}
