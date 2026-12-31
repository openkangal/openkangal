// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfer, the Part Design dress-up, driven through the session like a user.

use crate::command::{FieldValue, Pick, SelFilter, SelItem};
use crate::doc::{ChamferMode, ChamferObject, FeatureId, FeatureKind, Propagation};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity, Support};
use glam::DVec2;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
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
        sk.add((c).clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A 40 x 20 x 10 block: elements 1..4 are the sides y = 0, x = 40,
/// y = 20, x = 0; the top is EndCap 1.
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let curves: Vec<SketchEntity> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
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

/// The edge between two faces, as a name.
fn edge_name(a: FaceName, b: FaceName) -> SubName {
    let mut faces = vec![a, b];
    faces.sort();
    SubName::Edge(faces.into())
}

/// The top edge of the block at y = 0 (top / side 1).
fn top_front(pad: FeatureId) -> SubName {
    edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 1))
}

/// Clicks the face, edge or vertex called `name` in the view.
fn click(s: &mut Session, name: &SubName, additive: bool) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(name).expect("the name resolves");
    let feature = shape.feature;
    s.click_sub(feature, sub, additive);
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume()
}

fn faces_of_role(s: &Session, feature: FeatureId, role: Role) -> Vec<FaceName> {
    s.cx.build.shapes[0]
        .faces
        .iter()
        .filter(|f| f.feature == feature && f.role == role)
        .copied()
        .collect()
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn chamfer_data(s: &Session, id: FeatureId) -> crate::doc::Chamfer {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Chamfer(c) => c.clone(),
        k => panic!("not a chamfer: {k:?}"),
    }
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

#[test]
fn command_first_opens_the_dialog_empty_and_takes_edges() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    // The dialog is open at once, with an empty box: not an error.
    assert_eq!(s.active_id(), Some("edge_chamfer"));
    assert_eq!(s.request().pick, Some(SelFilter::EdgeOrFace));
    assert_eq!(s.error, None);
    assert_eq!(s.prompt(), "Select the edges or faces to chamfer");
    assert_eq!(
        row(&s, "f_chamfer_objects"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    assert!(s.preview.is_none());
    // OK without objects says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_chamfer_no_objects"));
    assert_eq!(s.active_id(), Some("edge_chamfer"));
    // A vertex is not taken.
    let vertex = SubName::Vertex({
        let mut f = vec![
            face(pad, Role::EndCap, 1),
            face(pad, Role::Side, 1),
            face(pad, Role::Side, 2),
        ];
        f.sort();
        f.into()
    });
    click(&mut s, &vertex, false);
    assert!(chamfer_data_of_dialog(&s).is_none());
    // The edge: the box shows it, the preview replaces the body.
    click(&mut s, &top_front(pad), false);
    assert!(matches!(
        row(&s, "f_chamfer_objects"),
        FieldValue::Slot {
            filled: Some(Pick::Sub(_, SubRef::Edge(_))),
            ..
        }
    ));
    let body = s.cx.build.shapes[0].feature;
    assert!(s.preview.is_some());
    assert_eq!(s.preview_replaces(), Some(body));
    // Highlighted while the dialog is open.
    assert!(s
        .cx
        .selection
        .iter()
        .any(|i| matches!(i, SelItem::Sub { name, .. } if *name == top_front(pad))));
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let id = last(&s);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Chamfer.1");
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    // 45 degrees on a right angle: 2 x 2 removed along 40.
    assert!((volume(&s) - (8000.0 - 2.0 * 2.0 * 40.0 / 2.0)).abs() < 1e-6);
    assert_eq!(
        faces_of_role(&s, id, Role::Chamfer),
        vec![face(id, Role::Chamfer, 1)]
    );
    assert_eq!(s.cx.build.shapes[0].solid.faces.len(), 7);
    // The tree shows it under the body; the selection is the new feature.
    assert!(s.cx.doc.tree().contains(&(id, 2)));
    assert!(s.cx.is_selected(id));
}

/// The chamfer data the dialog would create (its objects), if any.
fn chamfer_data_of_dialog(s: &Session) -> Option<usize> {
    match row(s, "f_chamfer_objects") {
        FieldValue::Slot {
            filled: Some(Pick::Several(n)),
            ..
        } => Some(n),
        FieldValue::Slot {
            filled: Some(_), ..
        } => Some(1),
        _ => None,
    }
}

#[test]
fn selection_first_takes_the_selected_edges_and_a_second_click_removes_one() {
    let (mut s, pad) = block();
    let back = edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 3));
    click(&mut s, &top_front(pad), false);
    click(&mut s, &back, true);
    assert!(s.run("edge_chamfer"));
    assert_eq!(chamfer_data_of_dialog(&s), Some(2));
    assert_eq!(
        row(&s, "f_chamfer_objects"),
        FieldValue::Slot {
            filled: Some(Pick::Several(2)),
            active: true
        }
    );
    assert_eq!(s.pick_name(&Pick::Several(2)), "2 elements");
    // Clicking a selected edge again takes it out.
    click(&mut s, &back, false);
    assert_eq!(chamfer_data_of_dialog(&s), Some(1));
    click(&mut s, &back, false);
    assert_eq!(chamfer_data_of_dialog(&s), Some(2));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert!((volume(&s) - (8000.0 - 2.0 * 0.5 * 40.0)).abs() < 1e-6);
    assert_eq!(
        faces_of_role(&s, id, Role::Chamfer),
        vec![face(id, Role::Chamfer, 1), face(id, Role::Chamfer, 2)]
    );
}

/// The y range of the top face of the block (EndCap 1).
fn top_y_min(s: &Session, pad: FeatureId) -> f64 {
    let shape = &s.cx.build.shapes[0];
    let SubRef::Face(f) = shape
        .resolve(&SubName::Face(face(pad, Role::EndCap, 1)))
        .unwrap()
    else {
        unreachable!()
    };
    shape
        .mesh
        .tris
        .iter()
        .filter(|t| t.face as usize == f)
        .flat_map(|t| t.p)
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn both_modes_and_reverse() {
    for (mode, reversed) in [
        (ChamferMode::TwoLengths, false),
        (ChamferMode::TwoLengths, true),
        (ChamferMode::LengthAngle, false),
        (ChamferMode::LengthAngle, true),
    ] {
        let (mut s, pad) = block();
        click(&mut s, &top_front(pad), false);
        assert!(s.run("edge_chamfer"));
        let selected = ChamferMode::ALL.iter().position(|m| *m == mode).unwrap();
        s.set_field(
            "f_chamfer_mode",
            FieldValue::Choice {
                options: crate::commands::CHAMFER_MODES,
                selected,
            },
        );
        s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
        // The third row follows the mode.
        let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
        match mode {
            ChamferMode::TwoLengths => {
                assert!(keys.contains(&"f_chamfer_length2"));
                assert!(!keys.contains(&"f_chamfer_angle"));
                s.set_field("f_chamfer_length2", FieldValue::Length(3.0));
            }
            _ => {
                assert!(keys.contains(&"f_chamfer_angle"));
                // tan 60 deg: length 2 is 2 sqrt 3 on the other face.
                s.set_field("f_chamfer_angle", FieldValue::Angle(60f64.to_radians()));
            }
        }
        s.set_field("f_chamfer_reverse", FieldValue::Bool(reversed));
        s.ok();
        let id = last(&s);
        assert_eq!(s.cx.build.error(id), None, "{mode:?} {reversed}");
        assert_valid(&s);
        let c = chamfer_data(&s, id);
        assert_eq!((c.mode, c.reversed), (mode, reversed));
        let other = match mode {
            ChamferMode::TwoLengths => 3.0,
            _ => 2.0 * 3f64.sqrt(),
        };
        let expected = 8000.0 - 2.0 * other * 40.0 / 2.0;
        assert!(
            (volume(&s) - expected).abs() < 1e-6,
            "{mode:?}: {} vs {expected}",
            volume(&s)
        );
        // Length 1 is on one face, and Reverse puts it on the other: the
        // top face is cut back by one length or the other.
        let cut = top_y_min(&s, pad);
        let on_top = [2.0, other];
        assert!(on_top.iter().any(|l| (cut - l).abs() < 1e-9), "{cut}");
        let (mut s2, pad2) = block();
        click(&mut s2, &top_front(pad2), false);
        assert!(s2.run("edge_chamfer"));
        s2.set_field(
            "f_chamfer_mode",
            FieldValue::Choice {
                options: crate::commands::CHAMFER_MODES,
                selected,
            },
        );
        s2.set_field("f_chamfer_length1", FieldValue::Length(2.0));
        s2.set_field("f_chamfer_length2", FieldValue::Length(3.0));
        s2.set_field("f_chamfer_angle", FieldValue::Angle(60f64.to_radians()));
        s2.set_field("f_chamfer_reverse", FieldValue::Bool(!reversed));
        s2.ok();
        let flipped = top_y_min(&s2, pad2);
        assert!(
            (flipped - cut).abs() > 0.5,
            "Reverse moves length 1: {cut} {flipped}"
        );
    }
}

#[test]
fn a_face_stands_for_all_its_edges() {
    let (mut s, pad) = block();
    assert!(s.run("edge_chamfer"));
    click(&mut s, &SubName::Face(face(pad, Role::EndCap, 1)), false);
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    let c = chamfer_data(&s, id);
    assert_eq!(
        c.objects,
        vec![ChamferObject::Face(face(pad, Role::EndCap, 1))]
    );
    // Four edges of 1 mm at 45 degrees, mitred at the four corners.
    let d = 1.0;
    let removed = d * d * (2.0 * 40.0 + 2.0 * 20.0) / 2.0 - 4.0 * d * d * d / 3.0;
    assert!((volume(&s) - (8000.0 - removed)).abs() < 1e-6);
    // One object: the four chamfer faces share its number, told apart by piece.
    let mut chamfers = faces_of_role(&s, id, Role::Chamfer);
    chamfers.sort();
    let pieces: Vec<u32> = chamfers.iter().map(|f| f.piece).collect();
    assert_eq!(pieces, vec![0, 1, 2, 3]);
    assert!(chamfers.iter().all(|f| f.element == ElementId(1)));
}

/// A stadium: two lines joined by tangent half circles (radius 5).
fn stadium() -> (Session, FeatureId) {
    let mut s = Session::new();
    let curves = [
        line(v(0.0, 0.0), v(20.0, 0.0)),
        SketchEntity::Arc {
            center: v(20.0, 5.0),
            start: v(20.0, 0.0),
            end: v(20.0, 10.0),
        },
        line(v(20.0, 10.0), v(0.0, 10.0)),
        SketchEntity::Arc {
            center: v(0.0, 5.0),
            start: v(0.0, 10.0),
            end: v(0.0, 0.0),
        },
    ];
    let pad = pad(&mut s, &curves, 5.0);
    (s, pad)
}

#[test]
fn tangency_propagation_chamfers_the_whole_rim_and_minimal_the_line_alone() {
    let (mut s, pad) = stadium();
    let before = volume(&s);
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_chamfer"));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    // The selected edge is object 1; the three propagated ones are 0.
    let chamfers = faces_of_role(&s, id, Role::Chamfer);
    assert_eq!(chamfers.len(), 4, "{chamfers:?}");
    assert_eq!(
        chamfers
            .iter()
            .filter(|f| f.element == ElementId(1))
            .count(),
        1
    );
    // 1 mm at 45 degrees around the rim: two lines of 20 and a full turn
    // of radius 5 (Pappus: the section's centroid at 5 - 1/3).
    let removed = 0.5 * 2.0 * 20.0 + 0.5 * 2.0 * PI * (5.0 - 1.0 / 3.0);
    let got = before - volume(&s);
    assert!((got - removed).abs() < 1e-2 * removed, "{got} vs {removed}");

    // Minimal propagation: only the selected line is chamfered; the chamfer
    // stops at the half circles with a step face at each end.
    s.activate(id);
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options: crate::commands::CHAMFER_PROPAGATIONS,
            selected: 1,
        },
    );
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(!keys.contains(&"f_chamfer_state"), "{keys:?}");
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(chamfer_data(&s, id).propagation, Propagation::Minimal);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    assert_eq!(
        faces_of_role(&s, id, Role::Chamfer),
        vec![face(id, Role::Chamfer, 1)]
    );
    let steps = faces_of_role(&s, id, Role::Corner);
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert_ne!(steps[0], steps[1]);
    let got = before - volume(&s);
    assert!((got - 0.5 * 20.0).abs() < 1e-6, "{got}");
    // Undo goes back to the whole rim, redo to the line alone.
    s.run("undo");
    assert!((before - volume(&s) - removed).abs() < 1e-2 * removed);
    s.run("redo");
    assert!((before - volume(&s) - 0.5 * 20.0).abs() < 1e-6);
}

/// The y range of face `name` of the block.
fn face_y_range(s: &Session, name: FaceName) -> (f64, f64) {
    let shape = &s.cx.build.shapes[0];
    let SubRef::Face(f) = shape.resolve(&SubName::Face(name)).unwrap() else {
        unreachable!()
    };
    shape
        .mesh
        .tris
        .iter()
        .filter(|t| t.face as usize == f)
        .flat_map(|t| t.p)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        })
}

#[test]
fn reverse_flips_every_chain() {
    // Two edges with no face in common: the top front and the bottom back.
    let mut cuts = Vec::new();
    for reversed in [false, true] {
        let (mut s, pad) = block();
        click(&mut s, &top_front(pad), false);
        click(
            &mut s,
            &edge_name(face(pad, Role::StartCap, 1), face(pad, Role::Side, 3)),
            true,
        );
        assert!(s.run("edge_chamfer"));
        s.set_field(
            "f_chamfer_mode",
            FieldValue::Choice {
                options: crate::commands::CHAMFER_MODES,
                selected: 1,
            },
        );
        s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
        s.set_field("f_chamfer_length2", FieldValue::Length(3.0));
        s.set_field("f_chamfer_reverse", FieldValue::Bool(reversed));
        s.ok();
        let id = last(&s);
        assert_eq!(s.cx.build.error(id), None, "reversed {reversed}");
        assert_valid(&s);
        assert_eq!(chamfer_data(&s, id).reversed, reversed);
        assert!((volume(&s) - (8000.0 - 2.0 * 3.0 * 40.0)).abs() < 1e-6);
        // How far the top is cut back at the front, the bottom at the back.
        let top = face_y_range(&s, face(pad, Role::EndCap, 1)).0;
        let bottom = 20.0 - face_y_range(&s, face(pad, Role::StartCap, 1)).1;
        for cut in [top, bottom] {
            assert!(
                (cut - 2.0).abs() < 1e-9 || (cut - 3.0).abs() < 1e-9,
                "{cut}"
            );
        }
        cuts.push((top, bottom));
        // Saved and opened again: the same chamfer.
        let text = s.document_text();
        let mut t = Session::new();
        assert!(t.opened(&text, None));
        assert_eq!(chamfer_data(&t, id), chamfer_data(&s, id));
        assert!((volume(&t) - volume(&s)).abs() < 1e-9);
        assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);
    }
    // Reverse puts length 1 on the other face of both edges.
    assert!((cuts[0].0 + cuts[1].0 - 5.0).abs() < 1e-9, "{cuts:?}");
    assert!((cuts[0].1 + cuts[1].1 - 5.0).abs() < 1e-9, "{cuts:?}");
}

/// Sets the first limit length of Pad.1 (`pad`) to `height`, through its
/// dialog.
fn repad(s: &mut Session, pad: FeatureId, height: f64) {
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn a_chamfer_that_does_not_fit_is_refused_at_ok_and_fails_later_in_words() {
    let (mut s, pad) = block();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_chamfer"));
    let features = s.cx.doc.state.features.len();
    // Deeper than the block is high: the dialog already says so.
    s.set_field("f_chamfer_length1", FieldValue::Length(12.0));
    assert!(s.preview.is_none());
    assert!(s.field_text("f_chamfer_state").contains("does not fit"));
    // OK is refused with the reason, the dialog keeps its values (the
    // update error), nothing is added.
    s.ok();
    assert_eq!(s.error, Some("err_chamfer_fit"));
    assert_eq!(s.active_id(), Some("edge_chamfer"));
    assert_eq!(row(&s, "f_chamfer_length1"), FieldValue::Length(12.0));
    assert_eq!(s.cx.doc.state.features.len(), features);
    // A chamfer that fits now, and a pad made lower afterwards: the chamfer
    // stays in the tree as failed, the body as it was before it.
    s.set_field("f_chamfer_length1", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    repad(&mut s, pad, 5.0);
    assert_eq!(s.cx.build.error(id), Some("err_chamfer_fit"));
    let text = s.cx.build.error_text(s.lang, id).unwrap();
    assert!(text.contains("Pad.1"), "{text}");
    assert!((volume(&s) - 4000.0).abs() < 1e-9);
    assert_valid(&s);
    // Redefining it shows the same reason in the dialog.
    s.activate(id);
    assert!(s.field_text("f_chamfer_state").contains("does not fit"));
    s.cancel();
    // A value out of range is refused at OK, the dialog stays.
    s.activate(id);
    s.set_field("f_chamfer_length1", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_chamfer_value"));
    assert_eq!(s.active_id(), Some("edge_chamfer"));
    // An angle of 90° or more is never taken.
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    for deg in [90.0f64, 120.0] {
        s.set_field("f_chamfer_angle", FieldValue::Angle(deg.to_radians()));
        s.ok();
        assert_eq!(s.error, Some("err_chamfer_value"), "{deg}");
        assert_eq!(s.active_id(), Some("edge_chamfer"));
    }
    s.cancel();
    // An edge that no longer exists upstream: the chamfer names it.
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Chamfer(c)) = s.cx.doc.feature_mut(id).map(|f| &mut f.kind) {
        c.length1 = 1.0;
        c.objects = vec![ChamferObject::Edge(
            vec![face(pad, Role::EndCap, 1), face(pad, Role::Side, 9)].into(),
        )];
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.error(id), Some("err_ref_missing"));
    assert!(s
        .cx
        .build
        .error_text(s.lang, id)
        .unwrap()
        .contains("Pad.1\\Side.9"));
}

#[test]
fn undo_redo_save_open_and_redefine() {
    let (mut s, pad) = block();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_chamfer"));
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    let chamfered = volume(&s);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!((volume(&s) - 8000.0).abs() < 1e-9);
    assert!(s.run("redo"));
    assert!((volume(&s) - chamfered).abs() < 1e-9);

    // Save and open: the same chamfer, by name.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(chamfer_data(&t, id), chamfer_data(&s, id));
    assert!((volume(&t) - chamfered).abs() < 1e-9);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition by double-click: the dialog shows the stored values.
    s.activate(id);
    assert_eq!(s.active_id(), Some("edge_chamfer"));
    assert_eq!(s.editing(), Some(id));
    assert_eq!(row(&s, "f_chamfer_length1"), FieldValue::Length(2.0));
    assert_eq!(chamfer_data_of_dialog(&s), Some(1));
    // A second edge, picked on the chamfered solid, and a new length.
    let side = edge_name(face(pad, Role::Side, 1), face(pad, Role::Side, 2));
    click(&mut s, &side, false);
    assert_eq!(chamfer_data_of_dialog(&s), Some(2));
    // The chamfer face of the first edge stands for it: clicking it removes it.
    click(&mut s, &SubName::Face(face(id, Role::Chamfer, 1)), false);
    assert_eq!(chamfer_data_of_dialog(&s), Some(1));
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.cx.build.error(id), None);
    let c = chamfer_data(&s, id);
    assert_eq!(c.objects, vec![ChamferObject::from_sub(&side).unwrap()]);
    // The vertical edge is 10 long.
    assert!((volume(&s) - (8000.0 - 0.5 * 10.0)).abs() < 1e-6);
    assert_eq!(s.cx.doc.state.features.len(), 7, "redefined, not added");
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_chamfer_length1", FieldValue::Length(3.0));
    s.cancel();
    assert_eq!(chamfer_data(&s, id).length1, 1.0);
}

#[test]
fn a_pocket_after_a_chamfer_keeps_it_and_names_survive_upstream_edits() {
    let (mut s, pad) = block();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_chamfer"));
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    let chamfer_face = SubName::Face(face(id, Role::Chamfer, 1));

    // A through hole from below, after the chamfer.
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: v(20.0, 10.0),
            radius: 3.0,
        });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    let pocket = last(&s);
    assert_eq!(s.cx.build.errors, vec![]);
    assert_valid(&s);
    assert!(s.cx.build.shapes[0].resolve(&chamfer_face).is_ok());
    let expected = 8000.0 - 2.0 * 2.0 * 40.0 / 2.0 - PI * 9.0 * 10.0;
    assert!((volume(&s) - expected).abs() < 0.5, "{}", volume(&s));
    assert!(s.cx.build.shapes[0]
        .faces
        .iter()
        .any(|f| f.feature == pocket));

    // A sketch on the chamfer face: later features see it by name.
    s.cx.doc.checkpoint();
    let on_chamfer = s.cx.doc.add(
        "Sketch",
        FeatureKind::Sketch(crate::sketch::Sketch::new(Support::Face(face(
            id,
            Role::Chamfer,
            1,
        )))),
    );
    s.run("fit_all");
    assert_eq!(s.cx.build.error(on_chamfer), None);
    let plane = s.cx.sketch_plane(on_chamfer).unwrap();
    let n = plane.normal();
    assert!(n.y < -0.5 && n.z > 0.5, "{n:?}");

    // The pad gets taller: the chamfer follows its edge.
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.first.length = 15.0;
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.errors, vec![]);
    // The pocket still goes 10 deep from below: a blind hole now.
    let expected = 12000.0 - 2.0 * 2.0 * 40.0 / 2.0 - PI * 9.0 * 10.0;
    assert!((volume(&s) - expected).abs() < 0.5, "{}", volume(&s));
    assert!(s.cx.build.shapes[0].resolve(&chamfer_face).is_ok());
    // The chamfer depends on the pad: deleting the pad deletes it.
    assert!(s.cx.doc.users_of(pad).contains(&id));
}
