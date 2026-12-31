// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures of realistic parts: those of
//! `kangal-commands/tests/complex_parts.rs`, built by the same code, rendered
//! isometric with shaded edges and from one more side, plus failure states.

#[path = "../../kangal-commands/tests/support/complex.rs"]
mod complex;
#[path = "../../kangal-commands/tests/support/parts.rs"]
mod parts;

use super::{gpu, harness, snap, App};
use egui_kittest::Harness;
use kangal_core::session::Session;

/// Builds a part in the window's session and frames it.
fn part(build: impl FnOnce(&mut Session)) -> Harness<'static, App> {
    let mut h = harness();
    let s: &mut Session = &mut h.state_mut().session;
    build(s);
    s.click_empty();
    assert!(s.run("view_shading_edges"));
    h.run_steps(2);
    h
}

/// Turns the view and frames the part, then compares the picture.
fn view(h: &mut Harness<'static, App>, view: &str, name: &str) {
    let s: &mut Session = &mut h.state_mut().session;
    assert!(s.run(view));
    h.run_steps(30);
    let s: &mut Session = &mut h.state_mut().session;
    assert!(s.run("fit_all"));
    h.run_steps(30);
    snap(h, name);
}

#[test]
fn complex_bracket() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::bracket(s);
    });
    view(&mut h, "view_iso", "complex_bracket_iso");
    view(&mut h, "view_bottom", "complex_bracket_bottom");
}

#[test]
fn complex_flange() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::flange(s);
    });
    view(&mut h, "view_iso", "complex_flange_iso");
    view(&mut h, "view_front", "complex_flange_front");
}

#[test]
fn complex_housing() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::housing_shell(s);
    });
    view(&mut h, "view_iso", "complex_housing_open_iso");
    let s: &mut Session = &mut h.state_mut().session;
    complex::housing_lid(s);
    let pb = parts::id(s, "PartBody");
    complex::in_work_body(s, pb);
    let lid = parts::id(s, "Body.2");
    complex::boolean(s, "boolean_add", lid).unwrap();
    s.click_empty();
    view(&mut h, "view_iso", "complex_housing_closed_iso");
}

#[test]
fn complex_shaft() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::stepped_shaft(s);
    });
    view(&mut h, "view_iso", "complex_shaft_iso");
    view(&mut h, "view_top", "complex_shaft_top");
}

#[test]
fn complex_plate() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::plate(s);
    });
    view(&mut h, "view_iso", "complex_plate_iso");
    // T = 0: the pad fails and everything after it with it.
    let s: &mut Session = &mut h.state_mut().session;
    let t = s.resolve_param("T").unwrap();
    s.set_parameter(&t, "0").unwrap();
    s.click_empty();
    view(&mut h, "view_iso", "complex_plate_failed");
}

/// A point on the pocket circle sits at a distance from the plate's bottom
/// edge; H = 100 moves the circle by its formula out of that point's reach, so
/// the sketch cannot be solved: it is red in the tree, the pocket after it is
/// not updated, and Update Diagnosis lists the sketch alone. The plate is shown
/// without the pocket.
#[test]
fn complex_plate_unsolved_sketch() {
    let _gpu = gpu();
    let mut h = part(|s| {
        let p = complex::plate(s);
        complex::plate_second_radius(s, &p);
    });
    let s: &mut Session = &mut h.state_mut().session;
    let hp = s.resolve_param("H").unwrap();
    s.set_parameter(&hp, "100").unwrap();
    assert_eq!(
        s.diagnosis_rows().len(),
        1,
        "the sketch; the pocket is not updated"
    );
    s.click_empty();
    view(&mut h, "view_iso", "complex_plate_unsolved");
}

#[test]
fn complex_multibody() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::mb_block(s);
        complex::mb_cylinder(s);
        complex::mb_bicone(s);
    });
    view(&mut h, "view_iso", "complex_multibody_bodies");
    let s: &mut Session = &mut h.state_mut().session;
    let pb = parts::id(s, "PartBody");
    complex::in_work_body(s, pb);
    let (cyl, bic) = (parts::id(s, "Body.2"), parts::id(s, "Body.3"));
    complex::boolean(s, "boolean_remove", cyl).unwrap();
    complex::boolean(s, "boolean_add", bic).unwrap();
    s.click_empty();
    view(&mut h, "view_iso", "complex_multibody_result");
}

#[test]
fn complex_reference_part() {
    let _gpu = gpu();
    let mut h = part(|s| {
        complex::reference_part(s);
    });
    view(&mut h, "view_iso", "complex_reference_iso");
}
