// SPDX-License-Identifier: AGPL-3.0-or-later
//! Output Feature and Profile Feature driven like a user
//! (docs/design/sketch-outputs.md).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    let found = s.cx.doc.state.features.iter().find(|f| f.name == name);
    found.unwrap_or_else(|| panic!("no {name}")).id
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn draw(s: &mut Session, command: &str, points: &[DVec2]) -> ElementId {
    s.click_empty();
    assert!(s.run(command), "{command}");
    let before = sketch(s).elements.len();
    for &p in points {
        s.point(p, 0.0);
    }
    let id = sketch(s).elements[before].id;
    s.click_empty();
    id
}

/// A sketch with a rectangle 30 x 20 and a circle of radius 5 beside it.
fn two_outlines() -> (Session, ElementId, ElementId) {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    let side = draw(&mut s, "rectangle", &[v(0.0, 0.0), v(30.0, 20.0)]);
    let ring = draw(&mut s, "circle", &[v(50.0, 10.0), v(55.0, 10.0)]);
    (s, side, ring)
}

fn ok(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
}

/// The length of the edges of a curve feature.
fn length(s: &Session, name: &str) -> f64 {
    let body = s.cx.build.body(id_of(s, name)).expect("the curve");
    let run = |e: &kangal_kernel::brep::Edge| {
        let at = |k: u32| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 2000.0);
        (0..2000).map(|k| at(k).distance(at(k + 1))).sum::<f64>()
    };
    body.solid.edges.iter().map(run).sum()
}

#[test]
fn an_output_leaves_the_profile_and_follows_the_sketch() {
    let (mut s, _, ring) = two_outlines();
    s.click_element(ring, false);
    assert!(s.run("sketch_output"));
    ok(&mut s);
    assert_eq!(
        sketch(&s).element(ring).unwrap().role,
        ElementRole::Construction
    );
    s.run("exit_sketch");
    let around = 10.0 * std::f64::consts::PI;
    assert!((length(&s, "Output.1") - around).abs() < 1e-3);
    // The pad takes the rectangle only.
    let sk = id_of(&s, "Sketch.1");
    s.click(sk, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    ok(&mut s);
    let volume = |s: &Session, name: &str| {
        let pad = id_of(s, name);
        s.cx.build.shape(pad).expect("the pad").mesh.volume()
    };
    assert!((volume(&s, "Pad.1") - 6000.0).abs() < 1e-6);
    // The circle grows: the output with it.
    if let Some(e) = (s.cx.doc.sketch_mut(sk).unwrap().elements.iter_mut()).find(|e| e.id == ring) {
        e.curve = SketchEntity::Circle {
            center: v(50.0, 10.0),
            radius: 8.0,
        };
    }
    s.refresh();
    assert!((length(&s, "Output.1") - 1.6 * around).abs() < 2e-3);
    // It is an ordinary curve in the file.
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    assert!((length(&t, "Output.1") - 1.6 * around).abs() < 2e-3);
}

#[test]
fn two_pads_take_two_profiles_of_one_sketch() {
    let (mut s, side, ring) = two_outlines();
    for (element, name, taken) in [(side, "Profile.1", 4), (ring, "Profile.2", 1)] {
        s.click_empty();
        assert!(s.run("sketch_profile"));
        s.click_element(element, false);
        let row = s.dialog_row("so_taken").unwrap().value;
        assert_eq!(row, FieldValue::Count(taken), "{name}");
        ok(&mut s);
    }
    // Elements that do not meet are refused, and taken when asked to.
    s.click_empty();
    assert!(s.run("sketch_profile"));
    s.click_element(side, false);
    s.click_element(ring, false);
    let before = s.cx.doc.state.features.len();
    s.ok();
    assert!(s.error.is_some());
    assert_eq!(s.cx.doc.state.features.len(), before);
    s.cancel();
    s.run("exit_sketch");
    assert!((length(&s, "Profile.1") - 100.0).abs() < 1e-6);
    for (name, pad, depth) in [("Profile.1", "Pad.1", 10.0), ("Profile.2", "Pad.2", 4.0)] {
        s.click_empty();
        assert!(s.run("pad"));
        let profile = id_of(&s, name);
        s.click(profile, false);
        s.set_field("f_length", FieldValue::Length(depth));
        ok(&mut s);
        let made = id_of(&s, pad);
        assert_eq!(s.cx.build.error(made), None, "{pad}");
    }
    // Both in one body: the slab and the disc beside it.
    let last = id_of(&s, "Pad.2");
    let volume = s.cx.build.shape(last).unwrap().mesh.volume();
    let want = 6000.0 + 100.0 * std::f64::consts::PI;
    println!("volume {volume}, exactly {want}");
    assert!((volume - want).abs() < 0.01 * want);
}
