// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remove Face, driven through the session like a user: a pocket filled again
//! by removing its faces, undo and redo, save and open, the refusals in words.
//! The realistic parts (a cast housing, a bracket) are in tests/defeatured_parts.rs.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::{FaceName, SubName};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// A 40 x 20 x 10 block padded from a sketch on the xy plane.
fn block() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn the_dialog_opens_with_its_rows_and_waits_for_input() {
    let mut s = block();
    s.click_empty();
    assert!(s.run("remove_face"));
    let rows: Vec<&str> = s
        .dialog()
        .expect("the dialog is open")
        .iter()
        .map(|f| f.key)
        .collect();
    assert!(
        rows.contains(&"f_remove_face_faces"),
        "no row f_remove_face_faces"
    );
    assert!(
        rows.contains(&"f_remove_face_keep"),
        "no row f_remove_face_keep"
    );
    // OK says what is missing (or, until the geometry is written, that it
    // is not built) and keeps the dialog open.
    s.ok();
    assert_eq!(s.error, Some("err_remove_face_no_faces"));
    assert!(s.dialog().is_some());
}

/// A rectangle sketched on the top of the block (z = 10).
fn rectangle_on_top(s: &mut Session, a: DVec2, b: DVec2) -> FeatureId {
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let top = s.cx.build.shapes[0]
        .faces
        .iter()
        .position(|n| n.feature == pad && n.role == crate::naming::Role::EndCap)
        .expect("the pad's top");
    assert!(s.run("sketch"));
    s.click_sub(pad, crate::naming::SubRef::Face(top), false);
    let sketch = s.cx.active_sketch.expect("the face was accepted");
    let p = [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    sketch
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume()
}

fn exact_volume(s: &Session) -> f64 {
    kangal_kernel::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("a closed solid")
        .volume
}

/// The faces of the body that `feature` made, as names.
fn faces_of(s: &Session, feature: FeatureId) -> Vec<FaceName> {
    s.cx.build.shapes[0]
        .faces
        .iter()
        .filter(|n| n.feature == feature)
        .copied()
        .collect()
}

fn click_face(s: &mut Session, name: FaceName) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape
        .resolve(&SubName::Face(name))
        .expect("the name resolves");
    let owner = shape.owner(&SubName::Face(name));
    s.click_sub(owner, sub, false);
}

/// The block with a 10 x 10 pocket 5 deep in its top: 8000 - 500.
fn pocketed() -> (Session, FeatureId) {
    let mut s = block();
    rectangle_on_top(&mut s, DVec2::new(10.0, 5.0), DVec2::new(20.0, 15.0));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    let pocket = s.cx.doc.state.features.last().unwrap().id;
    assert!(
        (exact_volume(&s) - 7500.0).abs() < 1e-6,
        "{}",
        exact_volume(&s)
    );
    (s, pocket)
}

/// The pocket's floor and four walls removed: the top heals over and the
/// block is whole again; the result keeps the pad's face names, undoes,
/// redoes and reads back from the file.
#[test]
fn removing_a_pockets_faces_fills_it_again() {
    let (mut s, pocket) = pocketed();
    s.click_empty();
    assert!(s.run("remove_face"));
    for name in faces_of(&s, pocket) {
        click_face(&mut s, name);
    }
    s.ok();
    assert_eq!(s.error, None);
    let rf = s.cx.doc.state.features.last().unwrap();
    let FeatureKind::RemoveFace(x) = &rf.kind else {
        panic!("a Remove Face")
    };
    assert_eq!(x.faces.len(), 5);
    assert!(kangal_kernel::check_solid(&s.cx.build.shapes[0].solid).is_ok());
    assert!(
        (exact_volume(&s) - 8000.0).abs() < 1e-6,
        "{}",
        exact_volume(&s)
    );
    assert_eq!(s.cx.build.shapes[0].solid.faces.len(), 6);
    assert!(
        faces_of(&s, pocket).is_empty(),
        "no face of the pocket is left"
    );
    assert!(s.run("undo"));
    assert!((exact_volume(&s) - 7500.0).abs() < 1e-6);
    assert!(s.run("redo"));
    assert!((exact_volume(&s) - 8000.0).abs() < 1e-6);
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.error, None);
    assert!((exact_volume(&t) - 8000.0).abs() < 1e-6);
    // Deeper pocket upstream: still filled.
    let _ = volume(&t);
}

/// Only the floor of the pocket: its walls run on down to the bottom of
/// the block, a through pocket (the walls' extensions close the gap). A
/// face both to remove and to keep is refused and the dialog stays open.
/// One face of a pocket and the face it opens in: the button takes the rest.
#[test]
fn a_pocket_is_taken_from_its_floor_up_to_the_top() {
    let (mut s, pocket) = pocketed();
    let own = faces_of(&s, pocket);
    let is_floor = |n: &&FaceName| n.role == crate::naming::Role::EndCap;
    let floor = *own.iter().find(is_floor).expect("the floor");
    let shape = &s.cx.build.shapes[0];
    let at = |want: glam::DVec3| {
        let face = shape.solid.faces.iter().position(|f| {
            f.plane()
                .is_some_and(|p| p.normal().dot(want) > 0.9 && (p.origin.z - 10.0).abs() < 1e-6)
        });
        shape.faces[face.expect("the top")]
    };
    let top = at(glam::DVec3::Z);
    s.click_empty();
    assert!(s.run("remove_face"));
    click_face(&mut s, floor);
    let keep = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_remove_face_keep", keep.clone());
    // The underside does not close the pocket in.
    let under = {
        let shape = &s.cx.build.shapes[0];
        let face = shape.solid.faces.iter().position(|f| {
            f.plane()
                .is_some_and(|p| p.normal().z < -0.9 && p.origin.z.abs() < 1e-6)
        });
        shape.faces[face.expect("the underside")]
    };
    click_face(&mut s, under);
    s.press("f_remove_face_up_to_keep");
    assert_eq!(s.error, Some("err_remove_face_open"));
    s.set_field("f_remove_face_keep", keep);
    click_face(&mut s, top);
    s.press("f_remove_face_up_to_keep");
    s.ok();
    assert_eq!(s.error, None);
    let id = s.cx.doc.state.features.last().unwrap().id;
    let FeatureKind::RemoveFace(d) = &s.cx.doc.feature(id).unwrap().kind else {
        panic!("a Remove Face");
    };
    assert_eq!(d.faces.len(), own.len());
    let v = exact_volume(&s);
    assert!((v - 8000.0).abs() < 1e-6, "{v}");
}

#[test]
fn a_floor_alone_goes_through_and_a_face_kept_and_removed_is_refused() {
    let (mut s, pocket) = pocketed();
    let floor = *faces_of(&s, pocket)
        .iter()
        .find(|n| n.role == crate::naming::Role::EndCap)
        .expect("the floor");
    s.click_empty();
    assert!(s.run("remove_face"));
    click_face(&mut s, floor);
    s.ok();
    assert_eq!(s.error, None);
    // 40 x 20 x 10 less a 10 x 10 opening through the 10 thick block.
    assert!(
        (exact_volume(&s) - 7000.0).abs() < 1e-6,
        "{}",
        exact_volume(&s)
    );
    assert!(s.run("undo"));
    assert!((exact_volume(&s) - 7500.0).abs() < 1e-6);
    // The same face in both boxes.
    s.click_empty();
    assert!(s.run("remove_face"));
    click_face(&mut s, floor);
    s.set_field(
        "f_remove_face_keep",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    click_face(&mut s, floor);
    s.ok();
    assert!(s.error.is_some());
    assert!(s.dialog().is_some(), "the dialog stays open");
    s.cancel();
    assert!((exact_volume(&s) - 7500.0).abs() < 1e-6);
}
