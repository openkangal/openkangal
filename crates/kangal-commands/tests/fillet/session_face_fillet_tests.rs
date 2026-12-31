// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Face-Face Fillet, driven through the session like a user: the round
//! at the foot of an angle bracket's wall that stands behind a step
//! (docs/design/fillet-options.md §6).

use super::fillet_options_tests::{choose, click_edge, close, exact_volume, last, pad};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// An angle bracket 40 wide, drawn from the side: floor 30 x 6, a wall 6
/// thick and 40 high, and a step 1.5 x 1 in the corner between them.
fn angle() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let p: Vec<DVec2> = [
        [0.0, 0.0],
        [30.0, 0.0],
        [30.0, 40.0],
        [24.0, 40.0],
        [24.0, 7.0],
        [22.5, 7.0],
        [22.5, 6.0],
        [0.0, 6.0],
    ]
    .map(DVec2::from)
    .to_vec();
    let lines: Vec<SketchEntity> = (0..p.len())
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        })
        .collect();
    pad(&mut s, &lines, 40.0);
    s.click_empty();
    s
}

/// Clicks the flat face that looks along `n` and passes `p`.
fn click_face(s: &mut Session, n: [f64; 3], p: [f64; 3]) {
    let shape = &s.cx.build.shapes[0];
    let (n, p) = (DVec3::from(n), DVec3::from(p));
    let f = shape
        .solid
        .faces
        .iter()
        .position(|f| {
            f.plane()
                .is_some_and(|q| q.normal().dot(n) > 0.999 && (q.origin - p).dot(n).abs() < 1e-6)
        })
        .expect("a face there");
    let feature = shape.feature;
    s.click_sub(feature, SubRef::Face(f), false);
}

fn own_face(s: &Session, id: FeatureId) -> FaceName {
    let faces = &s.cx.build.shapes[0].faces;
    let own: Vec<&FaceName> = faces.iter().filter(|f| f.feature == id).collect();
    assert_eq!(own.len(), 1);
    *own[0]
}

#[test]
fn the_foot_of_a_bracket_wall_is_rounded_over_its_step() {
    let mut s = angle();
    let v0 = exact_volume(&s);
    assert!(s.run("face_fillet"));
    s.ok();
    assert_eq!(s.error, Some("err_face_fillet_faces"));
    click_face(&mut s, [0.0, 1.0, 0.0], [5.0, 6.0, 0.0]);
    click_face(&mut s, [-1.0, 0.0, 0.0], [24.0, 20.0, 0.0]);
    s.set_field("f_fillet_radius", FieldValue::Length(8.0));
    assert!(
        s.preview.is_some(),
        "{}",
        s.field_text("f_face_fillet_state")
    );
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    // Without the step the corner gets the ball's spandrel; the step was
    // there already.
    let spandrel = |r: f64| r * r * (1.0 - PI / 4.0);
    close(exact_volume(&s), v0 + 40.0 * (spandrel(8.0) - 1.5));
    let name = own_face(&s, id);
    assert_eq!((name.role, name.element.0), (Role::Fillet, 1));

    // Redefined: a larger ball, the face keeps its name.
    s.activate(id);
    s.set_field("f_fillet_radius", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, None);
    close(exact_volume(&s), v0 + 40.0 * (spandrel(12.0) - 1.5));
    assert_eq!(own_face(&s, id), name);
    assert!(s.run("undo"));
    close(exact_volume(&s), v0 + 40.0 * (spandrel(8.0) - 1.5));
    assert!(s.run("redo"));

    let read = crate::doc::Document::from_json(&s.cx.doc.to_json()).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
}

#[test]
fn the_round_reaches_the_floors_edge_or_changes_its_radius() {
    let mut s = angle();
    let v0 = exact_volume(&s);
    let per_square = 1.0 - PI / 4.0;
    assert!(s.run("face_fillet"));
    click_face(&mut s, [0.0, 1.0, 0.0], [5.0, 6.0, 0.0]);
    click_face(&mut s, [-1.0, 0.0, 0.0], [24.0, 20.0, 0.0]);
    // Up to the floor's front edge: a ball of the floor's 24 mm.
    choose(&mut s, "f_face_fillet_size", 2);
    s.ok();
    assert_eq!(s.error, Some("err_face_fillet_hold"));
    click_edge(&mut s, [0.0, 6.0, 20.0]);
    s.ok();
    assert_eq!(s.error, None, "{}", s.field_text("f_face_fillet_state"));
    let id = last(&s);
    close(
        exact_volume(&s),
        v0 + 40.0 * (per_square * 24.0 * 24.0 - 1.5),
    );
    let read = crate::doc::Document::from_json(&s.cx.doc.to_json()).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
    let name = own_face(&s, id);

    // Redefined: evenly from 8 to 12 mm; the face keeps its name.
    s.activate(id);
    choose(&mut s, "f_face_fillet_size", 1);
    s.set_field("f_fillet_radius", FieldValue::Length(8.0));
    s.set_field("f_face_fillet_end_radius", FieldValue::Length(12.0));
    choose(&mut s, "f_fillet_variation", 1);
    s.ok();
    assert_eq!(s.error, None, "{}", s.field_text("f_face_fillet_state"));
    let squares = 40.0 * (64.0 + 96.0 + 144.0) / 3.0;
    close(exact_volume(&s), v0 + per_square * squares - 40.0 * 1.5);
    assert_eq!(own_face(&s, id), name);
}

#[test]
fn faces_the_ball_cannot_reach_are_refused_in_words() {
    let mut s = angle();
    assert!(s.run("face_fillet"));
    click_face(&mut s, [0.0, 1.0, 0.0], [5.0, 6.0, 0.0]);
    click_face(&mut s, [-1.0, 0.0, 0.0], [24.0, 20.0, 0.0]);
    // Inside the step: the ball touches the floor and the wall nowhere.
    s.set_field("f_fillet_radius", FieldValue::Length(0.5));
    assert!(s.preview.is_none());
    let said = s.field_text("f_face_fillet_state");
    assert!(said.contains("too small"), "{said}");
    s.ok();
    assert_eq!(s.error, Some("err_face_fillet_unsupported"));
    // A third face takes the second's place; a conic needs its parameter.
    choose(&mut s, "f_fillet_section", 1);
    s.set_field("f_fillet_radius", FieldValue::Length(6.0));
    s.set_field("f_fillet_conic", FieldValue::Number(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_fillet_shape"));
    s.cancel();
}
