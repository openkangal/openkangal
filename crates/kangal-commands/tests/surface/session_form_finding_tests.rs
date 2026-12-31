// SPDX-License-Identifier: AGPL-3.0-or-later
//! Form Finding (docs/design/form-finding.md) against shapes with closed
//! forms, driven through the session like a user.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::{PI, TAU};

const KIND: &str = "f_form_kind";
const MEMBRANE: usize = 1;
const HANGING: usize = 2;
const STANDING: usize = 3;

fn ring(radius: f64) -> Vec<SketchEntity> {
    vec![SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius,
    }]
}

fn rectangle(x: f64, y: f64) -> Vec<SketchEntity> {
    run_of_lines(&[v(0.0, 0.0), v(x, 0.0), v(x, y), v(0.0, y), v(0.0, 0.0)])
}

fn number(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Number(value));
}

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

/// How far `p` is from the surface.
fn off(s: &Session, f: FeatureId, p: DVec3) -> f64 {
    let faces = sheet(s, f).faces.iter();
    faces
        .map(|f| f.surface.eval(f.surface.project(p)).distance(p))
        .fold(f64::INFINITY, f64::min)
}

/// The dialog with the two rims of a tube of radius 50 and this length.
fn between_rims(s: &mut Session, length: f64) {
    let tube = wall(s, "xy plane", &ring(50.0), length);
    s.click_empty();
    assert!(s.run("gsd_form_finding"));
    click_edge(s, tube, p3(30.0, 40.0, 0.0));
    into_box(s, "f_form_second");
    click_edge(s, tube, p3(30.0, 40.0, length));
}

/// `r = c cosh(z / c)`, with the area `2 π c (h + c sinh(h / c) cosh(h / c))`.
#[test]
fn a_film_between_the_rims_of_a_tube_is_a_catenoid() {
    let mut s = Session::new();
    between_rims(&mut s, 50.0);
    let film = ok(&mut s);
    let h = 25.0;
    let mut c: f64 = 50.0;
    for _ in 0..200 {
        c = 50.0 / (h / c).cosh();
    }
    let want = TAU * c * (h + c * (h / c).sinh() * (h / c).cosh());
    println!("area {} for {want}", area(&s, film));
    assert!((area(&s, film) / want - 1.0).abs() < 3e-3);
    for k in 0..8 {
        let a = f64::from(k);
        let neck = p3(c * a.cos(), c * a.sin(), h);
        assert!(off(&s, film, neck) < 0.1);
        assert!(off(&s, film, p3(50.0 * a.cos(), 50.0 * a.sin(), 0.0)) < 1e-3);
    }
    let opened = round_trip(&mut s, film);
    assert!((area(&opened, film) - area(&s, film)).abs() < 1e-6);
    // Twice the tension along the axis: a wider neck.
    s.activate(film);
    s.set_field(KIND, choice(MEMBRANE));
    refused(&mut s, "err_gsd_missing");
    into_box(&mut s, "f_form_direction");
    let axis = id_of(&s, "xy plane");
    s.click(axis, false);
    number(&mut s, "f_form_tension", 2.0);
    let woven = ok(&mut s);
    assert!(off(&s, woven, p3(c, 0.0, h)) > 2.0);
}

/// A ball of radius `2 T / p`.
#[test]
fn pressure_makes_a_dome_of_a_film_over_a_ring() {
    let mut s = Session::new();
    let rim = sketch_on(&mut s, "xy plane", &ring(40.0));
    assert!(s.run("gsd_form_finding"));
    s.click(rim, false);
    number(&mut s, "f_form_tension", 3.0);
    number(&mut s, "f_form_pressure", 0.1);
    let dome = ok(&mut s);
    let (ball, down) = (60.0, 2000f64.sqrt());
    let want = TAU * ball * (ball - down);
    println!("area {} for {want}", area(&s, dome));
    assert!((area(&s, dome) / want - 1.0).abs() < 5e-3);
    let top = ball - down;
    let tops = [top, -top].map(|z| off(&s, dome, p3(0.0, 0.0, z)));
    assert!(tops[0].min(tops[1]) < 0.15, "{tops:?}");
    // The other way round it is on the other side.
    s.activate(dome);
    number(&mut s, "f_form_pressure", -0.1);
    let turned = ok(&mut s);
    let other = [top, -top].map(|z| off(&s, turned, p3(0.0, 0.0, z)));
    assert!((other[0] - tops[1]).abs() < 1e-3 && (other[1] - tops[0]).abs() < 1e-3);
    // More than the tension can hold.
    s.activate(turned);
    number(&mut s, "f_form_pressure", 1.0);
    s.ok();
    let why = s.error.unwrap();
    assert!(
        ["err_form_no_balance", "err_form_collapses"].contains(&why),
        "{why}"
    );
}

#[test]
fn a_vault_stands_over_a_rectangle_and_becomes_a_sail() {
    let mut s = Session::new();
    let plan = sketch_on(&mut s, "xy plane", &rectangle(120.0, 80.0));
    assert!(s.run("gsd_form_finding"));
    s.click(plan, false);
    s.set_field(KIND, choice(STANDING));
    s.set_field("f_form_rise", FieldValue::Length(25.0));
    let vault = ok(&mut s);
    assert_eq!(sheet(&s, vault).faces.len(), 1);
    assert!(off(&s, vault, p3(60.0, 40.0, 25.0)) < 0.05);
    assert!(off(&s, vault, p3(33.0, 0.0, 0.0)) < 1e-3);
    round_trip(&mut s, vault);
    // A flat sail between the corners: arcs of radius force over tension.
    s.activate(vault);
    s.set_field(KIND, choice(0));
    s.set_field("f_form_corners_only", FieldValue::Bool(true));
    number(&mut s, "f_form_tension", 2.0);
    number(&mut s, "f_form_cable", 400.0);
    let sail = ok(&mut s);
    let r: f64 = 200.0;
    let sag = |chord: f64| r - (r * r - 0.25 * chord * chord).sqrt();
    // The part of the rectangle left between the four arcs.
    let cut = |chord: f64| {
        let turn = 2.0 * (0.5 * chord / r).asin();
        0.5 * r * r * (turn - turn.sin())
    };
    let want = 120.0 * 80.0 - 2.0 * (cut(120.0) + cut(80.0));
    println!("area {} for {want}", area(&s, sail));
    assert!((area(&s, sail) / want - 1.0).abs() < 3e-3);
    let rim = |p: DVec3| {
        let edges = sheet(&s, sail).edges.iter();
        edges
            .map(|e| e.curve.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p))
            .fold(f64::INFINITY, f64::min)
    };
    assert!(rim(p3(60.0, sag(120.0), 0.0)) < 0.1);
    assert!(rim(p3(sag(80.0), 40.0, 0.0)) < 0.1);
}

/// `z = a (cosh(x / a) − 1) − rise` between two level lines.
#[test]
fn a_strip_between_two_lines_hangs_as_a_chain() {
    let mut s = Session::new();
    let lines = |x: f64| run_of_lines(&[v(x, 0.0), v(x, 40.0)]);
    let near = sketch_on(&mut s, "xy plane", &lines(-50.0));
    let far = sketch_on(&mut s, "xy plane", &lines(50.0));
    s.click_empty();
    assert!(s.run("gsd_form_finding"));
    s.set_field(KIND, choice(HANGING));
    s.click(near, false);
    into_box(&mut s, "f_form_second");
    s.click(far, false);
    s.set_field("f_form_rise", FieldValue::Length(30.0));
    let strip = ok(&mut s);
    // The `a` whose chain sags by 30 over 100.
    let (mut low, mut high) = (10.0f64, 1000.0f64);
    for _ in 0..100 {
        let a = 0.5 * (low + high);
        if a * ((50.0 / a).cosh() - 1.0) > 30.0 {
            low = a;
        } else {
            high = a;
        }
    }
    let a = low;
    for x in [0.0f64, 20.0, 45.0] {
        let z = a * ((x / a).cosh() - 1.0) - 30.0;
        assert!(off(&s, strip, p3(x, 20.0, z)) < 0.15, "{x}");
    }
    let want = 40.0 * 2.0 * a * (50.0 / a).sinh();
    assert!((area(&s, strip) / want - 1.0).abs() < 3e-3);
}

#[test]
fn what_gives_no_shape_is_refused() {
    let mut s = Session::new();
    // Rings farther apart than 1.3255 radii.
    between_rims(&mut s, 80.0);
    s.ok();
    let why = s.error.unwrap();
    assert!(
        ["err_form_no_balance", "err_form_collapses"].contains(&why),
        "{why}"
    );
    s.error = None;
    s.cancel();
    let open = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(9.0, 4.0)]),
    );
    s.click_empty();
    assert!(s.run("gsd_form_finding"));
    refused(&mut s, "err_gsd_missing");
    s.click(open, false);
    refused(&mut s, "err_form_open");
    s.cancel();
    let round = sketch_on(&mut s, "xy plane", &ring(20.0 / PI));
    s.click_empty();
    assert!(s.run("gsd_form_finding"));
    s.click(round, false);
    s.set_field("f_form_corners_only", FieldValue::Bool(true));
    refused(&mut s, "err_form_four_corners");
}
