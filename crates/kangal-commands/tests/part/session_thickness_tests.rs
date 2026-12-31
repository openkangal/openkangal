// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thickness, the Part Design dress-up (docs/design/thickness.md), driven
//! through the session like a user.

use crate::command::{FieldValue, Pick, SelFilter};
use crate::doc::{FeatureId, FeatureKind, OtherThickness, Thickness};
use crate::naming::{FaceName, Role, SubName};
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A sketch on the xy plane with `curves` (element ids 1, 2, ...), padded
/// by `height`. Returns the pad.
fn pad(s: &mut Session, curves: &[SketchEntity], height: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A 40 x 20 x 10 block: sides 1..4 at y = 0, x = 40, y = 20, x = 0; the
/// top is EndCap 1, the bottom StartCap 1.
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let curves: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    let pad = pad(&mut s, &curves, 10.0);
    (s, pad)
}

fn face(feature: FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

fn top(pad: FeatureId) -> FaceName {
    face(pad, Role::EndCap, 1)
}

/// Clicks the face, edge or vertex called `name` in the view.
fn click_sub(s: &mut Session, name: &SubName) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(name).expect("the name resolves");
    let feature = shape.owner(name);
    s.click_sub(feature, sub, false);
}

fn click(s: &mut Session, name: FaceName) {
    click_sub(s, &SubName::Face(name));
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume()
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

/// How many faces the box `key` holds, and whether it is active.
fn slot(s: &Session, key: &str) -> (usize, bool) {
    match row(s, key) {
        FieldValue::Slot { filled, active } => (
            match filled {
                None => 0,
                Some(Pick::Several(n)) => n,
                Some(_) => 1,
            },
            active,
        ),
        v => panic!("not a box: {v:?}"),
    }
}

fn data(s: &Session, id: FeatureId) -> Thickness {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Thickness(t) => t.clone(),
        k => panic!("not a thickness: {k:?}"),
    }
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

fn close(got: f64, expected: f64) {
    assert!((got - expected).abs() < 1e-6, "{got} vs {expected}");
}

#[test]
fn an_empty_dialog_waits_for_faces() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("thickness"));
    // The dialog opens at once with its two boxes empty: not an error.
    assert_eq!(s.active_id(), Some("thickness"));
    assert_eq!(s.request().pick, Some(SelFilter::Face));
    assert_eq!(s.error, None);
    assert_eq!(
        s.prompt(),
        "Select the faces to thicken with the default thickness (negative removes material); then OK"
    );
    assert_eq!(row(&s, "f_thickness_value"), FieldValue::Length(1.0));
    assert_eq!(slot(&s, "f_thickness_faces"), (0, true));
    assert_eq!(slot(&s, "f_thickness_others"), (0, false));
    assert!(s.preview.is_none());
    assert!(s
        .dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "f_thickness_state"));
    // OK without faces says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_thickness_no_faces"));
    assert_eq!(s.active_id(), Some("thickness"));
    click(&mut s, top(pad));
    assert_eq!(slot(&s, "f_thickness_faces"), (1, true));
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Thickness.1");
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), 8800.0);
    // Every face keeps its name, the moved top too.
    let faces = &s.cx.build.shapes[0].faces;
    assert_eq!(faces.len(), 6);
    assert!(faces.contains(&top(pad)));
    // The tree: Thickness.1 after the pad (and its sketch), in the body.
    let rows = s.cx.doc.tree();
    let at = |f: FeatureId| rows.iter().position(|r| r.0 == f).unwrap();
    assert_eq!(rows.last().unwrap().0, id);
    assert_eq!(rows[at(id)].1, rows[at(pad)].1);
    assert_valid(&s);
}

#[test]
fn selection_first_fills_the_default_faces() {
    let (mut s, pad) = block();
    click(&mut s, top(pad));
    assert!(s.run("thickness"));
    assert_eq!(slot(&s, "f_thickness_faces"), (1, true));
    s.set_field("f_thickness_value", FieldValue::Length(-3.0));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 40.0 * 20.0 * 7.0);
}

#[test]
fn default_and_other_thickness_faces() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("thickness"));
    // The top in by 2 (removes material).
    s.set_field("f_thickness_value", FieldValue::Length(-2.0));
    click(&mut s, top(pad));
    // The other box: each face its own thickness.
    s.set_field(
        "f_thickness_others",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(slot(&s, "f_thickness_others"), (0, true));
    assert_eq!(slot(&s, "f_thickness_faces"), (1, false));
    assert_eq!(
        s.prompt(),
        "Select the faces with their own thickness, and set it in Other thickness; then OK"
    );
    // The row starts at the default thickness.
    assert_eq!(row(&s, "f_thickness_other_value"), FieldValue::Length(-2.0));
    s.set_field("f_thickness_other_value", FieldValue::Length(3.0));
    click(&mut s, face(pad, Role::Side, 2));
    click(&mut s, face(pad, Role::Side, 4));
    s.set_field("f_thickness_other_value", FieldValue::Length(1.0));
    assert_eq!(slot(&s, "f_thickness_others"), (2, true));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(
        data(&s, id).others,
        vec![
            OtherThickness {
                face: face(pad, Role::Side, 2),
                thickness: 3.0,
                outside: None
            },
            OtherThickness {
                face: face(pad, Role::Side, 4),
                thickness: 1.0,
                outside: None
            },
        ]
    );
    // x from -1 to 43, z from 0 to 8.
    close(volume(&s), 44.0 * 20.0 * 8.0);
    // Each is a parameter of its own, the default one too.
    let p1 = ParamRef::feature(id, "OtherThickness.1".to_owned());
    let p2 = ParamRef::feature(id, "OtherThickness.2".to_owned());
    let t = ParamRef::feature(id, "Thickness".to_owned());
    assert_eq!(s.cx.doc.param_value(&p1).unwrap().0, 3.0);
    assert_eq!(s.cx.doc.param_value(&p2).unwrap().0, 1.0);
    assert_eq!(s.cx.doc.param_value(&t).unwrap().0, -2.0);
    s.set_parameter_value(&p1, 5.0).unwrap();
    close(volume(&s), 46.0 * 20.0 * 8.0);
    // A face picked into the other box leaves the default one.
    s.activate(id);
    s.set_field(
        "f_thickness_others",
        FieldValue::Slot {
            filled: Some(Pick::Several(2)),
            active: true,
        },
    );
    click(&mut s, top(pad));
    assert_eq!(slot(&s, "f_thickness_faces"), (0, false));
    assert_eq!(slot(&s, "f_thickness_others"), (3, true));
    s.cancel();
    assert_eq!(data(&s, id).faces, vec![top(pad)]);
    assert_valid(&s);
}

#[test]
fn the_thickness_follows_a_formula() {
    let (mut s, pad) = block();
    s.add_parameter(ParamKind::Length, Some("T"), Some("2"))
        .unwrap();
    s.click_empty();
    assert!(s.run("thickness"));
    click(&mut s, top(pad));
    s.set_field_formula("f_thickness_value", "=T").unwrap();
    assert_eq!(row(&s, "f_thickness_value"), FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let p = ParamRef::feature(id, "Thickness".to_owned());
    assert_eq!(s.cx.doc.formula_of(&p).as_deref(), Some("T"));
    close(volume(&s), 40.0 * 20.0 * 12.0);
    // A negative value removes material.
    let t = s.resolve_param("T").unwrap();
    s.set_parameter(&t, "-4").unwrap();
    close(volume(&s), 40.0 * 20.0 * 6.0);
    assert_valid(&s);
}

#[test]
fn undo_redo_save_open_and_redefine() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("thickness"));
    click(&mut s, top(pad));
    s.set_field("f_thickness_value", FieldValue::Length(2.5));
    s.ok();
    let id = last(&s);
    close(volume(&s), 40.0 * 20.0 * 12.5);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    close(volume(&s), 8000.0);
    assert!(s.run("redo"));
    close(volume(&s), 40.0 * 20.0 * 12.5);

    // Save and open: the same thickness, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(data(&t, id), data(&s, id));
    close(volume(&t), 40.0 * 20.0 * 12.5);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition: the boxes hold the faces; the end at x = 40 joins.
    s.activate(id);
    assert_eq!(s.active_id(), Some("thickness"));
    assert_eq!(row(&s, "f_thickness_value"), FieldValue::Length(2.5));
    assert_eq!(slot(&s, "f_thickness_faces"), (1, true));
    click(&mut s, face(pad, Role::Side, 2));
    assert_eq!(slot(&s, "f_thickness_faces"), (2, true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), 42.5 * 20.0 * 12.5);
    assert_eq!(s.cx.doc.state.features.len(), 7, "redefined, not added");
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_thickness_value", FieldValue::Length(-1.0));
    s.cancel();
    assert_eq!(data(&s, id).thickness, 2.5);
    assert_valid(&s);
}

#[test]
fn an_upstream_edit_keeps_the_thickness() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("thickness"));
    click(&mut s, top(pad));
    s.ok();
    let id = last(&s);
    // A sketch-based feature on the thickened top follows it.
    assert!(s.cx.build.shapes[0]
        .resolve(&SubName::Face(top(pad)))
        .is_ok());
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(15.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), 40.0 * 20.0 * 16.0);
    assert_valid(&s);
}

#[test]
fn a_thickness_that_cannot_be_made_is_refused_in_words() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("thickness"));
    click(&mut s, top(pad));
    let features = s.cx.doc.state.features.len();
    // In by more than the block is high: the dialog already says so.
    s.set_field("f_thickness_value", FieldValue::Length(-12.0));
    assert!(s.preview.is_none());
    let note = s.field_text("f_thickness_state");
    assert!(note.contains("does not fit"), "{note}");
    assert!(note.contains("Pad.1"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_thickness_fit"));
    assert_eq!(s.active_id(), Some("thickness"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    // Zero moves nothing.
    s.set_field("f_thickness_value", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_thickness_value"));
    s.cancel();

    // A thickness that fits, then a lower pad: failed in the tree, in
    // words.
    s.click_empty();
    assert!(s.run("thickness"));
    click(&mut s, top(pad));
    s.set_field("f_thickness_value", FieldValue::Length(-6.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.cx.build.error(id), Some("err_thickness_fit"));
    let text = s.cx.build.error_text(s.lang, id).unwrap();
    assert!(text.contains("Pad.1"), "{text}");
    close(volume(&s), 4000.0);
    assert_valid(&s);
}

#[test]
fn a_rounded_neighbour_gets_a_step_and_a_round_is_refused_in_words() {
    // The front top edge rounded: the top is tangent to the round, and a
    // step stands between them once it alone is moved.
    let (mut s, pad) = block();
    let edge = {
        let mut faces = vec![top(pad), face(pad, Role::Side, 1)];
        faces.sort();
        SubName::Edge(faces.into())
    };
    click_sub(&mut s, &edge);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    let fillet = last(&s);
    s.click_empty();
    assert!(s.run("thickness"));
    click(&mut s, top(pad));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let names = &s.cx.build.shapes[0].faces;
    assert!(names.contains(&top(pad)));
    assert!(names.contains(&face(fillet, Role::Fillet, 1)));
    assert!(names
        .iter()
        .any(|n| n.feature == id && n.role == Role::Side));
    assert_valid(&s);
    assert!(s.run("undo"));
    s.click_empty();
    assert!(s.run("thickness"));
    // The round itself in by more than its radius.
    s.set_field(
        "f_thickness_faces",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let round = face(fillet, Role::Fillet, 1);
    click(&mut s, top(pad));
    click(&mut s, round);
    click(&mut s, face(pad, Role::Side, 1));
    s.set_field("f_thickness_value", FieldValue::Length(-4.0));
    s.ok();
    assert_eq!(s.error, Some("err_thickness_curvature"));
    let note = s.field_text("f_thickness_state");
    assert!(note.contains("radius 3"), "{note}");
    // The three together by a smaller amount: the round shrinks to 1.
    s.set_field("f_thickness_value", FieldValue::Length(-2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_valid(&s);
}

/// A whole part: the block with its top thickened by
/// 2 and its end at x = 40 thinned by 3 (other thickness).
fn whole_part() -> Session {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("thickness"));
    s.set_field("f_thickness_value", FieldValue::Length(2.0));
    click(&mut s, top(pad));
    s.set_field(
        "f_thickness_others",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.set_field("f_thickness_other_value", FieldValue::Length(-3.0));
    click(&mut s, face(pad, Role::Side, 2));
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_saved_part_keeps_its_thickness() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    close(volume(&s), 37.0 * 20.0 * 12.0);
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn the_free_form_side_of_a_rib_is_thickened() {
    let (mut s, _rib, sides) = super::shell_tests::spline_pipe();
    let full = volume(&s);
    s.click_empty();
    assert!(s.run("thickness"));
    s.set_field("f_thickness_value", FieldValue::Length(0.5));
    // The side faces are tangent to each other: all take the thickness.
    for &side in &sides {
        click(&mut s, side);
    }
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_eq!(data(&s, id).faces, sides);
    // Every face keeps its name.
    let faces = &s.cx.build.shapes[0].faces;
    assert_eq!(faces.len(), sides.len() + 2);
    for side in &sides {
        assert!(faces.contains(side));
    }
    // Pappus: a disc of radius 2.5 against one of radius 2, along the same
    // center curve, between the same end planes (mesh volumes).
    let ratio = volume(&s) / full;
    assert!((ratio - 6.25 / 4.0).abs() < 1e-3, "{ratio}");
    assert_valid(&s);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid_deep(solid), Ok(()));
}
