// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of the measures (docs/design/general-options.md,
//! "Measuring" and "Inertia"), driven like a user.

use crate::command::{split_more, FieldValue, Pick};
use crate::common::plates::{
    exact_reading, face_where, field, id_of, is_cylinder, pad_of, plane_face, plate_with_hole, v,
};
use crate::doc::FeatureKind;
use crate::measure::{MeasureReach, Selection};
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use glam::DVec3;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * (1.0 + b.abs()), "{a} vs {b}");
}

fn reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
}

#[test]
fn a_kept_measure_keeps_how_it_was_taken() {
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("measure_between"));
    let rows = s.dialog().unwrap();
    let (basic, more) = split_more(&rows);
    assert!(basic.iter().any(|f| f.key == "f_m_keep"));
    assert!(more.iter().any(|f| f.key == "f_m_reach"));
    // From the hole's centre to the bottom face, the farthest corner.
    let hole = face_where(&s, is_cylinder);
    let bottom = plane_face(&s, -DVec3::Z, DVec3::ZERO);
    s.click_sub(body, hole, false);
    s.click_sub(body, bottom, false);
    choose(&mut s, "f_m_selection_1", Selection::Center.index());
    // The centre of a hole through a plate 20 thick stands 10 up; the hole
    // of radius 10 is open below it, so the rim is the nearest of the face.
    near(exact_reading(&s, "f_m_distance"), 200f64.sqrt());
    choose(&mut s, "f_m_reach", 1);
    let far = reading(&s, "f_m_distance_greatest");
    assert!(far > 200f64.sqrt());
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let (m, report) = s.kept_measures()[0].clone();
    assert!(report.rows.iter().any(|f| f.key == "f_m_distance_greatest"));
    let FeatureKind::Measure(def) = &s.cx.doc.feature(m).unwrap().kind else {
        panic!()
    };
    assert_eq!(def.selection, [Selection::Center, Selection::Any]);
    assert_eq!(def.reach, MeasureReach::Greatest);
    // Opened again it shows them, and they can be changed.
    s.activate(m);
    near(reading(&s, "f_m_distance_greatest"), far);
    choose(&mut s, "f_m_reach", 0);
    s.ok();
    let report = &s.kept_measures()[0].1;
    assert!(report.rows.iter().any(|f| f.key == "f_m_distance"));
}

#[test]
fn values_in_an_axis_system_and_whole_bodies() {
    let mut s = plate_with_hole();
    s.click_empty();
    assert!(s.run("axis_system"));
    s.ok();
    assert_eq!(s.error, None);
    let sys = id_of(&s, "Axis System.1");
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("measure_item"));
    s.click(body, false);
    let size = reading(&s, "f_m_size_z");
    near(size, 20.0);
    activate_box(&mut s, "f_m_axes");
    s.click(sys, false);
    assert!(matches!(
        field(&s, "f_m_axes"),
        FieldValue::Slot { filled: Some(Pick::Feature(id)), active: false } if id == sys
    ));
    near(reading(&s, "f_m_size_z"), 20.0);
    s.cancel();
    // A whole body and the part's origin.
    assert!(s.run("measure_between"));
    s.click(body, false);
    assert!(matches!(
        field(&s, "f_m_first"),
        FieldValue::Slot { filled: Some(Pick::Feature(id)), .. } if id == body
    ));
    s.cancel();
    // A feature just made or selected is not taken for its body.
    s.click(body, false);
    assert!(s.run("measure_between"));
    assert!(matches!(
        field(&s, "f_m_first"),
        FieldValue::Slot { filled: None, .. }
    ));
}

#[test]
fn a_plate_about_an_edge_with_another_density() {
    let mut s = Session::new();
    pad_of(&mut s, 80.0, 50.0, 10.0, Some((v(20.0, 25.0), 6.0)));
    s.click_empty();
    assert!(s.run("measure_inertia"));
    let light = reading(&s, "f_mi_mass");
    assert!(!s.field_enabled("f_mi_density_kg"));
    s.set_field("f_mi_own_density", FieldValue::Bool(true));
    s.set_field("f_mi_density_kg", FieldValue::Number(2700.0));
    near(reading(&s, "f_mi_mass"), 2.7 * light);
    // About the part's Z axis: the box less the bore, by the parallel axes.
    activate_box(&mut s, "f_mi_about");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    let rho = 2700.0e-9;
    let (plate, bore) = (
        80.0 * 50.0 * 10.0 * rho,
        std::f64::consts::PI * 36.0 * 10.0 * rho,
    );
    let moment = plate * (80.0f64.powi(2) + 50.0f64.powi(2)) / 3.0
        - bore * (18.0 + 20.0f64.powi(2) + 25.0f64.powi(2));
    near(reading(&s, "f_mi_axis_moment"), moment);
    let mass = reading(&s, "f_mi_mass");
    near(reading(&s, "f_mi_gyration"), (moment / mass).sqrt());
    // The next click chooses bodies again, one at a time.
    let body = id_of(&s, "PartBody");
    s.click(body, false);
    assert!(matches!(
        field(&s, "f_mi_target"),
        FieldValue::Slot { filled: Some(Pick::Feature(id)), active: true } if id == body
    ));
    s.click(body, false);
    assert!(matches!(
        field(&s, "f_mi_target"),
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    ));
}

/// Bottom to top to bottom again: each distance stays, their sum is shown,
/// and Keep measure keeps them all in one undo step.
#[test]
fn a_chain_goes_on_from_the_second_element() {
    let mut s = Session::new();
    pad_of(&mut s, 80.0, 50.0, 10.0, None);
    let body = id_of(&s, "PartBody");
    let bottom = plane_face(&s, -DVec3::Z, DVec3::ZERO);
    let top = plane_face(&s, DVec3::Z, DVec3::Z * 10.0);
    s.click_empty();
    assert!(s.run("measure_between"));
    s.set_field("f_m_chain", FieldValue::Bool(true));
    for face in [bottom, top, bottom, top] {
        s.click_sub(body, face, false);
    }
    near(reading(&s, "f_m_distance"), 10.0);
    near(reading(&s, "f_m_chain_total"), 30.0);
    assert_eq!(s.overlay().lines.len(), 3);
    let depth = s.cx.doc.undo_depth();
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let kept = (s.cx.doc.state.features.iter())
        .filter(|f| matches!(f.kind, FeatureKind::Measure(_)))
        .count();
    assert_eq!((kept, s.cx.doc.undo_depth()), (3, depth + 1));
}
