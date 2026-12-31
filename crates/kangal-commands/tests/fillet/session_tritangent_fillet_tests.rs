// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tritangent Fillet, driven through the session like a user: a bracket's base
//! plate with a stiffening rib, whose top becomes a full round; undo and redo,
//! save and open, redefine, the rib made thicker, the refusals in words.

use crate::command::{FieldValue, Pick};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;
use std::f64::consts::PI;

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A closed rectangle in the open sketch.
fn rectangle(s: &mut Session, a: DVec2, b: DVec2) {
    let sketch = s.cx.active_sketch.expect("a sketch is open");
    let p = [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
}

fn pad(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The face of `feature` with `role` and `element`.
fn face(feature: FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: crate::sketch::ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

fn click_face(s: &mut Session, name: FaceName) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape
        .resolve(&SubName::Face(name))
        .expect("the name resolves");
    let owner = shape.owner(&SubName::Face(name));
    s.click_sub(owner, sub, false);
}

fn exact_volume(s: &Session) -> f64 {
    kangal_kernel::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("a closed solid")
        .volume
}

/// A bracket: a base plate 80 x 40 x 8 and a rib 6 thick (y 17..23) and
/// 22 high on it, from x = 10 to x = 70. The rib's sketch lines are
/// elements 1..4: y = 17 (front), x = 70, y = 23 (back), x = 10.
fn bracket() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    rectangle(&mut s, DVec2::ZERO, DVec2::new(80.0, 40.0));
    let plate = pad(&mut s, 8.0);
    let top = s.cx.build.shapes[0]
        .faces
        .iter()
        .position(|n| n.feature == plate && n.role == Role::EndCap)
        .expect("the plate's top");
    assert!(s.run("sketch"));
    s.click_sub(plate, crate::naming::SubRef::Face(top), false);
    rectangle(&mut s, DVec2::new(10.0, 17.0), DVec2::new(70.0, 23.0));
    let rib = pad(&mut s, 22.0);
    assert!((exact_volume(&s) - (80.0 * 40.0 * 8.0 + 60.0 * 6.0 * 22.0)).abs() < 1e-6);
    (s, plate, rib)
}

fn slot(s: &Session, key: &str) -> (Option<usize>, bool) {
    let row = s
        .dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"));
    match row.value {
        FieldValue::Slot { filled, active } => (
            match filled {
                Some(Pick::Several(n)) => Some(n),
                Some(_) => Some(1),
                None => None,
            },
            active,
        ),
        other => panic!("{key} is {other:?}"),
    }
}

/// What the full round of a rib `w` wide over `len` takes away.
fn round_loss(w: f64, len: f64) -> f64 {
    let r = w / 2.0;
    (w * r - PI * r * r / 2.0) * len
}

#[test]
fn the_top_of_a_bracket_rib_becomes_a_full_round() {
    let (mut s, _plate, rib) = bracket();
    let v0 = exact_volume(&s);
    s.click_empty();
    assert!(s.run("tritangent_fillet"));
    // The dialog opens at once with empty boxes; OK says what is missing.
    assert_eq!(slot(&s, "f_tritangent_fillet_faces"), (None, true));
    assert_eq!(slot(&s, "f_tritangent_fillet_removed"), (None, false));
    s.ok();
    assert!(s.error.is_some());
    assert!(s.dialog().is_some());
    // The rib's two sides, then the top into the second box.
    click_face(&mut s, face(rib, Role::Side, 1));
    click_face(&mut s, face(rib, Role::Side, 3));
    assert_eq!(slot(&s, "f_tritangent_fillet_faces").0, Some(2));
    s.set_field(
        "f_tritangent_fillet_removed",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    click_face(&mut s, face(rib, Role::EndCap, 1));
    assert_eq!(slot(&s, "f_tritangent_fillet_removed").0, Some(1));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "TritangentFillet.1");
    let filleted = exact_volume(&s);
    assert!(
        (filleted - (v0 - round_loss(6.0, 60.0))).abs() < 1e-6,
        "{filleted}"
    );
    // The round is the feature's Fillet face; the sides keep their names;
    // the top is gone.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces.contains(&face(id, Role::Fillet, 1)));
    assert!(faces.contains(&face(rib, Role::Side, 1)));
    assert!(!faces.contains(&face(rib, Role::EndCap, 1)));

    // One undo step; redo brings it back.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.run("redo"));
    assert!((exact_volume(&s) - filleted).abs() < 1e-9);

    // Saved and opened: the same body.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert!((exact_volume(&t) - filleted).abs() < 1e-9);

    // A double-click opens the dialog with both boxes filled.
    s.activate(id);
    assert_eq!(s.active_id(), Some("tritangent_fillet"));
    assert_eq!(slot(&s, "f_tritangent_fillet_faces").0, Some(2));
    assert_eq!(slot(&s, "f_tritangent_fillet_removed").0, Some(1));
    s.cancel();

    // The rib made taller: the round follows on top.
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(rib).map(|f| &mut f.kind) {
        p.first.length = 30.0;
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.error(id), None);
    let taller = 80.0 * 40.0 * 8.0 + 60.0 * 6.0 * 30.0 - round_loss(6.0, 60.0);
    assert!(
        (exact_volume(&s) - taller).abs() < 1e-6,
        "{}",
        exact_volume(&s)
    );
}

#[test]
fn faces_that_cannot_be_rounded_are_refused_in_words() {
    let (mut s, plate, rib) = bracket();
    s.click_empty();
    assert!(s.run("tritangent_fillet"));
    // The rib's side and top and the plate's side run in no one direction:
    // refused, naming them.
    click_face(&mut s, face(rib, Role::Side, 1));
    click_face(&mut s, face(plate, Role::Side, 2));
    s.set_field(
        "f_tritangent_fillet_removed",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    click_face(&mut s, face(rib, Role::EndCap, 1));
    s.ok();
    assert_eq!(s.error, Some("err_tritangent_fillet_unsupported"));
    assert!(s.dialog().is_some(), "the dialog stays open");
    let note = s.field_text("f_tritangent_fillet_state");
    assert!(note.contains("one direction"), "{note}");
    // A third face in the first box takes the place of the second.
    s.set_field(
        "f_tritangent_fillet_faces",
        FieldValue::Slot {
            filled: Some(Pick::Several(2)),
            active: true,
        },
    );
    click_face(&mut s, face(rib, Role::Side, 3));
    assert_eq!(slot(&s, "f_tritangent_fillet_faces").0, Some(2));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(last(&s)), None);
}
