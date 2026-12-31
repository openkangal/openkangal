// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirror, Rectangular and Circular Pattern, driven through the session like a
//! user: volumes against hand-computed values, the parameter modes, removed
//! instances, redefinition, delete, undo / redo, save / open, names of
//! instances, refusals (docs/design/features.md §13).

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{
    AngularMode, Document, FeatureId, FeatureKind, Problem, SpacingMode, FORMAT_VERSION,
};
use crate::naming::{FaceName, Instance, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn selected(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A sketch on the xy plane with `lines` as a closed polygon and `circles`.
fn sketch(s: &mut Session, polygon: &[DVec2], circles: &[(DVec2, f64)]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for i in 0..polygon.len() {
        sk.add(SketchEntity::Line {
            a: polygon[i],
            b: polygon[(i + 1) % polygon.len()],
        });
    }
    for &(center, radius) in circles {
        sk.add(SketchEntity::Circle { center, radius });
    }
    assert!(s.run("exit_sketch"));
    id
}

/// Pads (or pockets) the sketch just made from `z0` to `z1` along +z
/// (a pocket goes along -z from the sketch: `z1` is then its depth below).
fn extrude(s: &mut Session, command: &str, first: f64, second: f64) -> FeatureId {
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    selected(s)
}

/// A block [x0, x1] x [y0, y1] x [z0, z1].
fn block(
    s: &mut Session,
    (x0, y0): (f64, f64),
    (x1, y1): (f64, f64),
    z0: f64,
    z1: f64,
) -> FeatureId {
    sketch(s, &[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)], &[]);
    extrude(s, "pad", z1, -z0)
}

/// A blind round pocket of `radius` at `c`, `depth` down from z = 0.
fn round_pocket(s: &mut Session, c: DVec2, radius: f64, depth: f64) -> FeatureId {
    sketch(s, &[], &[(c, radius)]);
    extrude(s, "pocket", depth, 0.0)
}

/// The exact volume of `body`'s shape, after checking it.
fn volume_of(s: &Session, body: FeatureId) -> f64 {
    assert!(!s.cx.build.any_failed(), "{:?}", s.cx.build.errors);
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap_or_else(|| panic!("body {body:?} has no shape"));
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    crate::measure::solid_properties(&shape.solid)
        .expect("measurable")
        .volume
}

fn volume(s: &Session) -> f64 {
    volume_of(s, s.cx.doc.main_body().unwrap())
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

/// A click on a box (makes it active; empties the active one).
fn click_box(s: &mut Session, key: &str) {
    let filled = match row(s, key) {
        FieldValue::Slot { filled, active } => (!active).then_some(filled).flatten(),
        other => panic!("{key} is no box: {other:?}"),
    };
    s.set_field(
        key,
        FieldValue::Slot {
            filled,
            active: true,
        },
    );
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn has_row(s: &Session, key: &str) -> bool {
    s.dialog()
        .is_some_and(|rows| rows.iter().any(|f| f.key == key))
}

fn kind(s: &Session, id: FeatureId) -> FeatureKind {
    s.cx.doc.feature(id).unwrap().kind.clone()
}

const BLOCK: f64 = 60.0 * 40.0 * 10.0;
/// One hole of the 3 x 2 tests: radius 3, 5 deep.
const HOLE: f64 = PI * 9.0 * 5.0;

/// The block z -10..0 with a round pocket at (10, 10) and a rectangular
/// pattern of the pocket started (3 along x, 2 along y, both 20 apart),
/// waiting for OK.
fn holes_3x2_dialog() -> (Session, FeatureId) {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (60.0, 40.0), -10.0, 0.0);
    let pocket = round_pocket(&mut s, v(10.0, 10.0), 3.0, 5.0);
    assert!(close(volume(&s), BLOCK - HOLE));
    // The pocket selected first fills the object box.
    s.click(pocket, false);
    assert!(s.run("rect_pattern"));
    assert_eq!(
        row(&s, "f_pat_objects"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(pocket)),
            active: false
        }
    );
    assert_eq!(
        s.prompt(),
        "Select the direction (a plane, a planar face, a straight edge, a line) or a curve to go along"
    );
    // First direction: along x (the yz plane's normal), 3 x 20.
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_instances1", int(3));
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    // Second direction: along y (the zx plane's normal), 2 x 20.
    s.set_field("f_pat_instances2", int(2));
    click_box(&mut s, "f_pat_reference2");
    let zx = id_of(&s, "zx plane");
    s.click(zx, false);
    (s, pocket)
}

#[test]
fn a_spacing_smaller_than_the_feature_warns_that_the_instances_overlap() {
    let (mut s, _) = holes_3x2_dialog();
    assert!(!has_row(&s, "f_pat_overlap"), "holes 20 apart do not meet");
    // The holes are 6 wide: 4 apart they overlap. A warning, not a refusal.
    s.set_field("f_pat_spacing1", FieldValue::Length(4.0));
    assert!(has_row(&s, "f_pat_overlap"));
    assert_eq!(row(&s, "f_pat_overlap"), FieldValue::Info("pat_overlap"));
    assert!(s.preview.is_some(), "the preview is still made");
    // Back to a roomy spacing: the warning goes.
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    assert!(!has_row(&s, "f_pat_overlap"));
    // Overlap in the second direction is found too.
    s.set_field("f_pat_spacing2", FieldValue::Length(2.0));
    assert!(has_row(&s, "f_pat_overlap"));
    s.ok();
    assert_eq!(s.error, None, "OK is not refused");
}

#[test]
fn a_pocket_patterned_3_by_2_removes_six_holes() {
    let (mut s, pocket) = holes_3x2_dialog();
    assert!(
        s.preview_replaces().is_some(),
        "the preview is the whole body"
    );
    let preview = s.preview.as_ref().expect("a preview");
    assert!(close_mesh(preview.volume(), BLOCK - 6.0 * HOLE));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert_eq!(s.cx.doc.feature(pattern).unwrap().name, "RectPattern.1");
    assert!(close(volume(&s), BLOCK - 6.0 * HOLE), "{}", volume(&s));
    assert_eq!(s.cx.doc.users_of(pocket), vec![pattern]);
    // The tree shows it under the body.
    let tree = s.cx.doc.tree();
    assert!(tree.contains(&(pattern, 2)), "{tree:?}");
    // The hole walls of instance 6 (x 50, y 30) are named after the pocket's.
    let wall = FaceName {
        feature: pattern,
        role: Role::Side,
        element: ElementId(1),
        piece: 0,
        instance: Some(Instance {
            of: pocket,
            number: 6,
        }),
        seen: None,
    };
    let shape = s.cx.build.shape(pattern).unwrap();
    let SubRef::Face(f) = shape.resolve(&SubName::Face(wall)).unwrap() else {
        unreachable!()
    };
    let c = axis_of(&shape.solid, f);
    assert!(
        (c.x - 50.0).abs() < 1e-6 && (c.y - 30.0).abs() < 1e-6,
        "{c}"
    );
}

/// A pattern of a feature that failed (its tool was made, the body could not take
/// it) does not cut. The update stops at the failed feature, so the
/// pattern is not updated. Here the pocket, grown to take all the block, fails
/// "removes all the material"; its copy 80 mm along x would still cut a corner.
#[test]
fn a_pattern_of_a_failed_feature_fails_too() {
    let (mut s, pocket) = holes_3x2_dialog();
    s.set_field("f_pat_instances1", int(2));
    s.set_field("f_pat_spacing1", FieldValue::Length(80.0));
    s.set_field("f_pat_instances2", int(1));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert!(close(volume(&s), BLOCK - HOLE), "{}", volume(&s));
    let FeatureKind::Pocket(ext) = kind(&s, pocket) else {
        panic!("a pocket");
    };
    let circle = s.cx.doc.sketch_mut(ext.sketch).unwrap();
    circle.elements[0].curve = SketchEntity::Circle {
        center: v(10.0, 10.0),
        radius: 60.0,
    };
    if let Some(FeatureKind::Pocket(p)) = s.cx.doc.feature_mut(pocket).map(|f| &mut f.kind) {
        p.first.length = 20.0;
    }
    s.refresh();
    assert_eq!(s.cx.build.error(pocket), Some("err_pocket_empty"));
    // The update stops at the pocket: the pattern is not updated, no failure
    // of its own, so its copies do not cut either.
    assert_eq!(s.cx.build.error(pattern), None);
    assert!(s.cx.build.not_updated.contains(&pattern));
    assert!(close(volume_of_failed(&s), BLOCK), "the block is kept");
}

/// The volume of the main body's shape, whatever failed.
fn volume_of_failed(s: &Session) -> f64 {
    let body = s.cx.doc.main_body().unwrap();
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap();
    crate::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume
}

/// The axis origin of a cylindrical face.
fn axis_of(solid: &kangal_kernel::brep::Solid, face: usize) -> DVec3 {
    match solid.faces[face].surface {
        kangal_kernel::brep::Surface::Cylinder(c) => c.frame.origin,
        ref other => panic!("not a cylinder: {other:?}"),
    }
}

/// Mesh volumes of cylinders are a little short.
fn close_mesh(a: f64, b: f64) -> bool {
    (a - b).abs() <= 2e-3 * b
}

#[test]
fn the_instances_follow_the_parameter_modes() {
    let (mut s, _) = holes_3x2_dialog();
    // Instance(s) & Length: 3 instances over 40 mm = 20 apart: the same.
    let modes = crate::commands::SPACING_MODES;
    let mode = |m: SpacingMode| FieldValue::Choice {
        options: modes,
        selected: SpacingMode::ALL.iter().position(|x| *x == m).unwrap(),
    };
    s.set_field("f_pat_mode1", mode(SpacingMode::InstancesLength));
    assert!(!has_row(&s, "f_pat_spacing1") && has_row(&s, "f_pat_length1"));
    s.set_field("f_pat_length1", FieldValue::Length(40.0));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert!(close(volume(&s), BLOCK - 6.0 * HOLE));
    // Spacing & Length: 20 apart over 45 mm gives 3 (as many as fit).
    s.activate(pattern);
    s.set_field("f_pat_mode1", mode(SpacingMode::SpacingLength));
    assert!(!has_row(&s, "f_pat_instances1"));
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    s.set_field("f_pat_length1", FieldValue::Length(45.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - 6.0 * HOLE));
    let FeatureKind::RectPattern(p) = kind(&s, pattern) else {
        panic!()
    };
    assert_eq!(p.first.layout(), Ok((3, 20.0)));
    // Spacing & Length 40 / 20: 0, 20, 40 -> x = 10, 30, 50 again; with
    // 30 mm only two fit.
    s.activate(pattern);
    s.set_field("f_pat_length1", FieldValue::Length(30.0));
    s.ok();
    assert!(close(volume(&s), BLOCK - 4.0 * HOLE), "{}", volume(&s));
}

#[test]
fn reverse_sends_the_instances_the_other_way() {
    let (mut s, pocket) = holes_3x2_dialog();
    // From the far corner: the pocket at (50, 30), reversed both ways.
    s.cancel();
    let sketch =
        s.cx.doc
            .feature(pocket)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    s.cx.doc.checkpoint();
    if let Some(SketchEntity::Circle { center, .. }) =
        s.cx.doc
            .sketch_mut(sketch)
            .unwrap()
            .elements
            .first_mut()
            .map(|e| &mut e.curve)
    {
        *center = v(50.0, 30.0);
    }
    s.click(pocket, false);
    assert!(s.run("rect_pattern"));
    let (yz, zx) = (id_of(&s, "yz plane"), id_of(&s, "zx plane"));
    s.click(yz, false);
    s.set_field("f_pat_instances2", int(2));
    click_box(&mut s, "f_pat_reference2");
    s.click(zx, false);
    // Not reversed, the copies leave the block: x 70, 90 and y 50 cut
    // nothing; the pocket copies beside the block remove no material.
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert!(close(volume(&s), BLOCK - HOLE), "{}", volume(&s));
    s.activate(pattern);
    s.set_field("f_pat_reversed1", FieldValue::Bool(true));
    s.set_field("f_pat_reversed2", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - 6.0 * HOLE), "{}", volume(&s));
}

#[test]
fn an_instance_point_clicked_in_the_view_is_removed_and_restored() {
    let (mut s, _) = holes_3x2_dialog();
    // Every instance but the original is a handle, in number order.
    let handles = s.overlay().handles;
    assert_eq!(handles.len(), 5);
    s.click_handle(1);
    assert_eq!(s.field_text("f_pat_skipped"), "3");
    // The removed instance keeps its handle (to bring it back) but loses
    // its filled point.
    assert_eq!(s.overlay().handles, handles);
    assert_eq!(s.overlay().points.len(), 5);
    s.click_handle(3);
    assert_eq!(s.field_text("f_pat_skipped"), "3, 5");
    s.click_handle(1);
    assert_eq!(s.field_text("f_pat_skipped"), "5");
    // A click beyond the handles is ignored.
    s.click_handle(9);
    assert_eq!(s.field_text("f_pat_skipped"), "5");
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - 5.0 * HOLE), "{}", volume(&s));
}

#[test]
fn removed_instances_are_not_made_and_the_list_is_kept() {
    let (mut s, _) = holes_3x2_dialog();
    assert_eq!(s.field_text("f_pat_skipped"), "none");
    s.set_field(
        "f_pat_instance",
        FieldValue::Integer {
            value: 3,
            min: 2,
            max: 6,
        },
    );
    s.press("f_pat_skip");
    s.set_field(
        "f_pat_instance",
        FieldValue::Integer {
            value: 5,
            min: 2,
            max: 6,
        },
    );
    s.press("f_pat_skip");
    assert_eq!(s.field_text("f_pat_skipped"), "3, 5");
    // Pressed again, an instance comes back.
    s.press("f_pat_skip");
    assert_eq!(s.field_text("f_pat_skipped"), "3");
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert!(close(volume(&s), BLOCK - 5.0 * HOLE), "{}", volume(&s));
    let FeatureKind::RectPattern(p) = kind(&s, pattern) else {
        panic!()
    };
    assert_eq!(p.skipped, vec![3]);
    // Fewer instances drop removed numbers beyond the count.
    s.activate(pattern);
    s.set_field("f_pat_instances1", int(1));
    assert_eq!(s.field_text("f_pat_skipped"), "none");
    s.cancel();
    // A file that removes an instance the pattern does not have is refused.
    let mut json: serde_json::Value = serde_json::from_str(&s.document_text()).unwrap();
    for f in json["document"]["features"].as_array_mut().unwrap() {
        if let Some(p) = f["kind"].get_mut("RectPattern") {
            p["skipped"] = serde_json::json!([9]);
        }
    }
    let err = Document::read(&json.to_string()).unwrap_err();
    assert_eq!(
        err.problem,
        Some(Problem::PatternInstance {
            feature: "RectPattern.1".into(),
            instance: 9
        })
    );
}

#[test]
fn whole_body_copies_that_share_a_face_or_overlap_unite() {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (10.0, 10.0), 0.0, 10.0);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    s.set_field(
        "f_pat_objects",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    assert_eq!(
        row(&s, "f_pat_current_solid"),
        FieldValue::Info("pat_current_solid")
    );
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    // Spacing = size: three cubes side by side, sharing faces.
    s.set_field("f_pat_spacing1", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert!(close(volume(&s), 3000.0), "{}", volume(&s));
    let shape = s.cx.build.shape(pattern).unwrap();
    assert_eq!(
        shape.solid.faces.len(),
        6,
        "the shared faces are gone: one box"
    );
    // Overlapping: 5 apart, 10 + 5 + 5 long.
    s.activate(pattern);
    s.set_field("f_pat_spacing1", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 2000.0), "{}", volume(&s));
    // Apart: three separate cubes in one body.
    s.activate(pattern);
    s.set_field("f_pat_spacing1", FieldValue::Length(15.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 3000.0), "{}", volume(&s));
}

#[test]
fn the_second_direction_needs_its_reference_and_ok_says_so() {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (10.0, 10.0), 0.0, 10.0);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    // Nothing picked yet: no note, OK says what is missing.
    assert!(!has_row(&s, "f_pattern_state"));
    s.ok();
    assert_eq!(s.error, Some("err_pattern_no_direction"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_instances2", int(3));
    s.ok();
    assert_eq!(s.error, Some("err_pattern_no_second_direction"));
    assert_eq!(s.active_id(), Some("rect_pattern"), "the dialog stays");
    click_box(&mut s, "f_pat_reference2");
    let zx = id_of(&s, "zx plane");
    s.click(zx, false);
    s.set_field("f_pat_spacing2", FieldValue::Length(10.0));
    s.set_field("f_pat_spacing1", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 9000.0), "3 x 3 cubes: {}", volume(&s));
}

#[test]
fn too_many_instances_and_bad_values_are_refused_with_a_reason() {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (10.0, 10.0), 0.0, 10.0);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    let (yz, zx) = (id_of(&s, "yz plane"), id_of(&s, "zx plane"));
    s.click(yz, false);
    s.set_field("f_pat_instances2", int(2));
    click_box(&mut s, "f_pat_reference2");
    s.click(zx, false);
    // 600 x 2 is refused before the kernel runs.
    s.set_field("f_pat_instances1", int(600));
    assert!(s.field_text("f_pattern_state").contains("at most 1000"));
    s.ok();
    assert_eq!(s.error, Some("err_pattern_too_many"));
    s.set_field("f_pat_instances1", int(3));
    s.set_field("f_pat_spacing1", FieldValue::Length(0.0));
    assert!(s.field_text("f_pattern_state").contains("greater than 0"));
    s.ok();
    assert_eq!(s.error, Some("err_pattern_spacing"));
}

#[test]
fn a_dress_up_or_a_feature_of_another_body_is_refused_as_object() {
    let mut s = Session::new();
    let pad = block(&mut s, (0.0, 0.0), (10.0, 10.0), 0.0, 10.0);
    // A chamfer on an edge of the top.
    let shape = s.cx.build.shape(pad).unwrap();
    let edge = (0..shape.solid.edges.len())
        .find(|&e| match shape.edge_name(e) {
            SubName::Edge(fs) => fs.iter().any(|f| f.role == Role::EndCap),
            _ => false,
        })
        .unwrap();
    let body = shape.feature;
    assert!(s.run("edge_chamfer"));
    s.click_sub(body, SubRef::Edge(edge), false);
    s.ok();
    assert_eq!(s.error, None);
    let chamfer = selected(&s);
    // A chamfer can be the object: copied 20 along x it finds no edge there,
    // and the pattern says it left that copy out.
    s.click_empty();
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.click(chamfer, false);
    assert!(
        s.field_text("f_pattern_state")
            .starts_with("Made without a copy of a fillet or chamfer"),
        "{}",
        s.field_text("f_pattern_state")
    );
    s.cancel();
    // A transformation of the body is refused with a reason.
    s.click_empty();
    assert!(s.run("part_translation"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s.set_field("f_tr_distance", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    let moved = selected(&s);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    s.click(yz, false);
    // The object box is active after the direction: the translation is
    // taken and refused with a reason.
    s.click(moved, false);
    assert!(
        s.field_text("f_pattern_state")
            .contains("Transformations cannot be copied"),
        "{}",
        s.field_text("f_pattern_state")
    );
    s.ok();
    assert_eq!(s.error, Some("err_pattern_object_kind"));
    // Clicked again it leaves the box: the current solid is copied.
    s.click(moved, false);
    assert!(!has_row(&s, "f_pattern_state"));
    s.cancel();
    // A pad of Body.2 is refused by a pattern of PartBody.
    assert!(s.run("insert_body"));
    let pad2 = block(&mut s, (30.0, 0.0), (40.0, 10.0), 0.0, 10.0);
    let part = s.cx.doc.main_body().unwrap();
    s.click(part, false);
    assert!(s.run("define_in_work_object"));
    assert!(s.run("rect_pattern"));
    s.click(yz, false);
    s.click(pad2, false);
    assert!(s.field_text("f_pattern_state").contains("another body"));
    s.ok();
    assert_eq!(s.error, Some("err_pattern_other_body"));
}

#[test]
fn redefine_delete_undo_redo_save_and_open() {
    let (mut s, pocket) = holes_3x2_dialog();
    s.ok();
    let pattern = selected(&s);
    let v6 = BLOCK - 6.0 * HOLE;
    assert!(close(volume(&s), v6));
    // Redefine: 2 x 2.
    s.activate(pattern);
    assert_eq!(s.active_id(), Some("rect_pattern"));
    assert_eq!(
        row(&s, "f_pat_instances1"),
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 1000
        }
    );
    s.set_field("f_pat_instances1", int(2));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - 4.0 * HOLE));
    // One undo step per OK.
    assert!(s.run("undo"));
    assert!(close(volume(&s), v6));
    assert!(s.run("redo"));
    assert!(close(volume(&s), BLOCK - 4.0 * HOLE));
    assert!(s.run("undo"));
    // Save and open: the same pattern and volume.
    let text = s.document_text();
    assert!(text.contains(&format!("\"version\": {FORMAT_VERSION}")));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(kind(&t, pattern), kind(&s, pattern));
    assert!(close(volume(&t), v6));
    // Deleting the pattern gives the single hole back; undo brings it back.
    s.click(pattern, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(pattern).is_none());
    assert!(close(volume(&s), BLOCK - HOLE));
    assert!(s.run("undo"));
    assert!(close(volume(&s), v6));
    // Deleting the pocket deletes the pattern that copies it.
    s.click(pocket, false);
    assert!(s.run("delete"));
    // The Delete dialog lists the pattern; OK with "Delete all children".
    assert_eq!(s.active_id(), Some("delete"));
    s.ok();
    assert!(s.cx.doc.feature(pattern).is_none());
    assert!(close(volume(&s), BLOCK));
}

/// A plate z -10..0 with a 10 x 10 x 10 boss at (5, 5) patterned 3 times
/// along x, `spacing` apart; returns the session, the boss and the pattern.
fn bosses(spacing: f64) -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (100.0, 20.0), -10.0, 0.0);
    let boss = block(&mut s, (5.0, 5.0), (15.0, 15.0), 0.0, 10.0);
    s.click(boss, false);
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_spacing1", FieldValue::Length(spacing));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    (s, boss, pattern)
}

#[test]
fn a_chamfer_on_an_edge_of_instance_3_survives_a_change_of_spacing() {
    let (mut s, boss, pattern) = bosses(30.0);
    let v0 = volume(&s);
    assert!(close(v0, 100.0 * 20.0 * 10.0 + 3000.0), "{v0}");
    // The top edge of instance 3 on its +x side (element 2 of the boss's
    // sketch is the side x = 15).
    let copy = |role, element| FaceName::new(boss, role, ElementId(element), 0).copied(pattern, 3);
    let mut faces = vec![copy(Role::EndCap, 1), copy(Role::Side, 2)];
    faces.sort();
    let edge = SubName::Edge(faces.clone().into());
    let part = s.cx.doc.main_body().unwrap();
    let sub =
        s.cx.build
            .shape(part)
            .unwrap()
            .resolve(&edge)
            .expect("the edge");
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    s.click_sub(part, sub, false);
    s.ok();
    assert_eq!(s.error, None);
    let chamfer = selected(&s);
    assert_eq!(s.cx.doc.users_of(pattern), vec![chamfer]);
    let cut = v0 - volume(&s);
    // A 1 mm 45 degree chamfer along 10 mm: 0.5 * 10.
    assert!(close(cut, 5.0), "{cut}");
    // The spacing changes: the chamfer follows instance 3 to x = 55..65.
    s.activate(pattern);
    s.set_field("f_pat_spacing1", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(
        s.cx.build.error(chamfer),
        None,
        "the chamfer still resolves"
    );
    assert!(close(v0 - volume(&s), 5.0));
    let shape = s.cx.build.shape(part).unwrap();
    let face = shape
        .faces
        .iter()
        .position(|f| f.feature == chamfer)
        .unwrap();
    let c = crate::body::face_center(&shape.solid, face);
    assert!(
        (c.x - 64.5).abs() < 0.6,
        "the chamfer is on instance 3: {c}"
    );
}

#[test]
fn a_selected_face_of_an_instance_survives_a_rebuild() {
    let (mut s, boss, pattern) = bosses(30.0);
    let top = FaceName::new(boss, Role::EndCap, ElementId(1), 0).copied(pattern, 2);
    let part = s.cx.doc.main_body().unwrap();
    let sub =
        s.cx.build
            .shape(part)
            .unwrap()
            .resolve(&SubName::Face(top))
            .unwrap();
    assert!(s.run("measure_item"));
    s.click_sub(part, sub, false);
    let area = |s: &Session| {
        s.dialog().unwrap().into_iter().find_map(|f| match f.value {
            FieldValue::Reading {
                value,
                unit: crate::command::Unit::Area,
                ..
            } => Some(value),
            _ => None,
        })
    };
    assert_eq!(area(&s).map(|a| close(a, 100.0)), Some(true));
    // The document changes under the open Measure (an agent edits it):
    // the held face is found again in the new build.
    if let Some(FeatureKind::RectPattern(p)) = s.cx.doc.feature_mut(pattern).map(|f| &mut f.kind) {
        p.first.spacing = 40.0;
    }
    s.set_field("f_no_such_row", FieldValue::Bool(false));
    let shape = s.cx.build.shape(part).unwrap();
    let SubRef::Face(f) = shape.resolve(&SubName::Face(top)).unwrap() else {
        unreachable!()
    };
    let c = crate::body::face_center(&shape.solid, f);
    assert!(
        (c.x - 50.0).abs() < 1e-6,
        "instance 2 moved to x 45..55: {c}"
    );
    assert_eq!(area(&s).map(|a| close(a, 100.0)), Some(true));
}

#[test]
fn a_pattern_in_a_second_body_then_added_to_partbody() {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (60.0, 10.0), -10.0, 0.0);
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    block(&mut s, (0.0, 0.0), (10.0, 10.0), 0.0, 10.0);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_spacing1", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert_eq!(s.cx.doc.body_of(pattern), Some(body2));
    assert!(close(volume_of(&s, body2), 3000.0));
    s.click(body2, false);
    assert!(s.run("boolean_add"));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 6000.0 + 3000.0), "{}", volume(&s));
    assert_eq!(s.cx.build.shapes.len(), 1);
}

// ---- Circular Pattern ----------------------------------------------------------------

/// A disc of radius 30, z -10..0, with a round pocket of radius 3 at
/// (20, 0), 5 deep; returns the session, the disc pad and the pocket.
fn disc_with_hole() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch(&mut s, &[], &[(v(0.0, 0.0), 30.0)]);
    let disc = extrude(&mut s, "pad", 0.0, 10.0);
    let pocket = round_pocket(&mut s, v(20.0, 0.0), 3.0, 5.0);
    (s, disc, pocket)
}

const DISC: f64 = PI * 900.0 * 10.0;

/// Starts Circular Pattern on `pocket` about the disc's cylindrical face.
fn circ_dialog(s: &mut Session, disc: FeatureId, pocket: FeatureId) {
    s.click(pocket, false);
    assert!(s.run("circ_pattern"));
    assert_eq!(
        s.prompt(),
        "Select the axis: a straight edge, a line or a cylindrical face"
    );
    let rim = FaceName::new(disc, Role::Side, ElementId(1), 0);
    let part = s.cx.doc.main_body().unwrap();
    let sub =
        s.cx.build
            .shape(part)
            .unwrap()
            .resolve(&SubName::Face(rim))
            .unwrap();
    s.click_sub(part, sub, false);
}

fn angular(m: AngularMode) -> FieldValue {
    FieldValue::Choice {
        options: crate::commands::ANGULAR_MODES,
        selected: AngularMode::ALL.iter().position(|x| *x == m).unwrap(),
    }
}

#[test]
fn six_holes_on_a_disc_in_a_complete_crown() {
    let (mut s, disc, pocket) = disc_with_hole();
    circ_dialog(&mut s, disc, pocket);
    s.set_field("f_cp_mode", angular(AngularMode::CompleteCrown));
    assert!(!has_row(&s, "f_cp_angle") && !has_row(&s, "f_cp_total"));
    s.set_field("f_cp_instances", int(6));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert_eq!(s.cx.doc.feature(pattern).unwrap().name, "CircPattern.1");
    assert!(close(volume(&s), DISC - 6.0 * HOLE), "{}", volume(&s));
    // Instance 2 is 60 degrees on.
    let wall = FaceName::new(pocket, Role::Side, ElementId(1), 0).copied(pattern, 2);
    let shape = s.cx.build.shape(pattern).unwrap();
    let SubRef::Face(f) = shape.resolve(&SubName::Face(wall)).unwrap() else {
        unreachable!()
    };
    let c = axis_of(&shape.solid, f);
    let want = DVec3::new(20.0 * (PI / 3.0).cos(), 20.0 * (PI / 3.0).sin(), c.z);
    assert!(c.distance(want) < 1e-6, "{c}");
}

/// The value of the parameter `path` of `feature`, as the tree, the
/// Formula dialog and MCP list it.
fn param(s: &Session, feature: FeatureId, path: &str) -> f64 {
    let target = crate::params::ParamRef::feature(feature, path.to_owned());
    s.param_rows()
        .into_iter()
        .find(|r| r.target == target)
        .unwrap_or_else(|| panic!("no parameter {path}"))
        .value
}

/// A complete crown reports its angular spacing as 360 deg / N and its total
/// angle as 360 deg, also when a formula drives the count; the other modes
/// report the value they derive, not the one last typed.
#[test]
fn a_complete_crown_reports_the_angles_it_makes() {
    let (mut s, disc, pocket) = disc_with_hole();
    circ_dialog(&mut s, disc, pocket);
    // The values the dialog starts with (45 and 135) must not show.
    s.set_field("f_cp_mode", angular(AngularMode::CompleteCrown));
    s.set_field("f_cp_instances", int(6));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    let deg = |v: f64| v.to_degrees();
    assert!((deg(param(&s, pattern, "AngularSpacing")) - 60.0).abs() < 1e-9);
    assert!((deg(param(&s, pattern, "TotalAngle")) - 360.0).abs() < 1e-9);
    // A formula on the count: the spacing follows it.
    s.add_parameter_value(crate::params::ParamKind::Integer, Some("Holes"), 6.0)
        .unwrap();
    let count = crate::params::ParamRef::feature(pattern, "Instances".to_owned());
    s.set_formula(&count, "Holes").unwrap();
    let holes = s.resolve_param("Holes").unwrap();
    s.set_parameter_value(&holes, 8.0).unwrap();
    assert_eq!(param(&s, pattern, "Instances"), 8.0);
    assert!((deg(param(&s, pattern, "AngularSpacing")) - 45.0).abs() < 1e-9);
    assert!((deg(param(&s, pattern, "TotalAngle")) - 360.0).abs() < 1e-9);
    assert!(close(volume(&s), DISC - 8.0 * HOLE), "{}", volume(&s));
    // A formula reading the spacing gets the made value.
    s.add_parameter(
        crate::params::ParamKind::Angle,
        Some("Step"),
        Some("`CircPattern.1\\AngularSpacing`"),
    )
    .unwrap();
    let step = s.resolve_param("Step").unwrap();
    let (v, _) = s.cx.doc.param_value(&step).unwrap();
    assert!((deg(v) - 45.0).abs() < 1e-9, "{}", deg(v));
    // Instance(s) & angular spacing: the total angle is first to last.
    s.remove_formula(&count);
    s.activate(pattern);
    s.set_field("f_cp_mode", angular(AngularMode::InstancesAngle));
    s.set_field("f_cp_instances", int(3));
    s.set_field("f_cp_angle", FieldValue::Angle(PI / 2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!((deg(param(&s, pattern, "TotalAngle")) - 180.0).abs() < 1e-9);
    // Angular spacing & total angle: the count is as many as fit.
    s.activate(pattern);
    s.set_field("f_cp_mode", angular(AngularMode::AngleTotal));
    s.set_field("f_cp_angle", FieldValue::Angle(PI / 4.0));
    s.set_field("f_cp_total", FieldValue::Angle(100f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(param(&s, pattern, "Instances"), 3.0);
}

#[test]
fn the_circular_modes_give_the_expected_angles() {
    let (mut s, disc, pocket) = disc_with_hole();
    circ_dialog(&mut s, disc, pocket);
    // Instance(s) & angular spacing: 3 at 90 degrees.
    s.set_field("f_cp_instances", int(3));
    s.set_field("f_cp_angle", FieldValue::Angle(PI / 2.0));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = selected(&s);
    assert!(close(volume(&s), DISC - 3.0 * HOLE));
    let FeatureKind::CircPattern(p) = kind(&s, pattern) else {
        panic!()
    };
    assert_eq!(p.layout(), Ok((3, PI / 2.0)));
    // Instance(s) & total angle 360: the last would lie on the first, so
    // 5 instances over 360 make 4 holes 90 degrees apart.
    s.activate(pattern);
    s.set_field("f_cp_mode", angular(AngularMode::InstancesTotal));
    s.set_field("f_cp_instances", int(5));
    s.set_field("f_cp_total", FieldValue::Angle(2.0 * PI));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), DISC - 4.0 * HOLE), "{}", volume(&s));
    // Angular spacing & total angle: 45 apart over 100 -> 3 instances.
    s.activate(pattern);
    s.set_field("f_cp_mode", angular(AngularMode::AngleTotal));
    assert!(!has_row(&s, "f_cp_instances"));
    s.set_field("f_cp_angle", FieldValue::Angle(PI / 4.0));
    s.set_field("f_cp_total", FieldValue::Angle(100f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), DISC - 3.0 * HOLE), "{}", volume(&s));
    // Reverse turns the other way: instance 2 at -45 degrees.
    s.activate(pattern);
    s.set_field("f_cp_reversed", FieldValue::Bool(true));
    s.ok();
    let wall = FaceName::new(pocket, Role::Side, ElementId(1), 0).copied(pattern, 2);
    let shape = s.cx.build.shape(pattern).unwrap();
    let SubRef::Face(f) = shape.resolve(&SubName::Face(wall)).unwrap() else {
        unreachable!()
    };
    let c = axis_of(&shape.solid, f);
    assert!(c.y < -10.0, "{c}");
}

#[test]
fn a_circular_pattern_without_axis_says_so_and_removes_instances() {
    let (mut s, disc, pocket) = disc_with_hole();
    s.click(pocket, false);
    assert!(s.run("circ_pattern"));
    s.ok();
    assert_eq!(s.error, Some("err_pattern_no_axis"));
    s.cancel();
    circ_dialog(&mut s, disc, pocket);
    s.set_field("f_cp_mode", angular(AngularMode::CompleteCrown));
    s.set_field("f_cp_instances", int(6));
    s.set_field(
        "f_pat_instance",
        FieldValue::Integer {
            value: 4,
            min: 2,
            max: 6,
        },
    );
    s.press("f_pat_skip");
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), DISC - 5.0 * HOLE));
}

// ---- Mirror ----------------------------------------------------------------------------

/// An L-shaped pad (area 150, 10 high): elements 1..6, element 6 the side
/// x = 0.
fn l_shape(s: &mut Session) -> FeatureId {
    sketch(
        s,
        &[
            v(0.0, 0.0),
            v(20.0, 0.0),
            v(20.0, 5.0),
            v(5.0, 5.0),
            v(5.0, 15.0),
            v(0.0, 15.0),
        ],
        &[],
    );
    extrude(s, "pad", 10.0, 0.0)
}

#[test]
fn mirror_of_an_l_shape_across_its_face_doubles_it() {
    let mut s = Session::new();
    let pad = l_shape(&mut s);
    assert!(close(volume(&s), 1500.0));
    let part = s.cx.doc.main_body().unwrap();
    let face = FaceName::new(pad, Role::Side, ElementId(6), 0);
    let sub =
        s.cx.build
            .shape(part)
            .unwrap()
            .resolve(&SubName::Face(face))
            .unwrap();
    s.click_empty();
    assert!(s.run("part_mirror"));
    assert_eq!(
        s.prompt(),
        "Select the mirroring element: a plane or a planar face"
    );
    s.click_sub(part, sub, false);
    assert_eq!(
        row(&s, "f_mirror_element"),
        FieldValue::Slot {
            filled: Some(Pick::Face(face)),
            active: false
        }
    );
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(s.error, None);
    let mirror = selected(&s);
    assert_eq!(s.cx.doc.feature(mirror).unwrap().name, "Mirror.1");
    assert!(close(volume(&s), 3000.0), "{}", volume(&s));
    // The original stays (Symmetry would move it): material on both sides.
    let shape = s.cx.build.shape(part).unwrap();
    let (lo, hi) = crate::body::bounds(&shape.solid).unwrap();
    assert!((lo.x + 20.0).abs() < 1e-6 && (hi.x - 20.0).abs() < 1e-6);
    // Redefined across the yz plane: the same (it is the face's plane).
    s.activate(mirror);
    click_box(&mut s, "f_mirror_element");
    click_box(&mut s, "f_mirror_element");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 3000.0));
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert!(close(volume(&s), 1500.0));
}

#[test]
fn a_mirrored_pocket_removes_and_needs_a_plane() {
    let mut s = Session::new();
    block(&mut s, (-30.0, 0.0), (30.0, 40.0), -10.0, 0.0);
    let pocket = round_pocket(&mut s, v(10.0, 10.0), 3.0, 5.0);
    s.click(pocket, false);
    assert!(s.run("part_mirror"));
    assert_eq!(
        row(&s, "f_mirror_objects"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(pocket)),
            active: false
        }
    );
    s.ok();
    assert_eq!(s.error, Some("err_mirror_no_element"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - 2.0 * HOLE), "{}", volume(&s));
}
