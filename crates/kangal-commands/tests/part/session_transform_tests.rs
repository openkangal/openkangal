// SPDX-License-Identifier: AGPL-3.0-or-later
//! Translation, Rotation and Symmetry of the body, driven through the session
//! like a user.

use crate::command::{FieldValue, Pick, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference, TranslationMode};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

/// The rectangle [x0, x1] x [y0, y1]: elements bottom, right, top, left.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<SketchEntity> {
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// A sketch on the plane feature `plane` holding `curves` (ids 1, 2, ...).
fn sketch(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add((c).clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

/// Pads the selected sketch by `length`.
fn pad_sketch(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.features.last().unwrap().id
}

/// The box [0, 40] x [0, 20] x [0, 10] (Pad.1 of Sketch.1).
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(0.0, 0.0, 40.0, 20.0));
    let pad = pad_sketch(&mut s, 10.0);
    (s, pad)
}

const BLOCK_VOLUME: f64 = 8000.0;

/// The body's box, volume and centre of gravity; checks the solid.
fn measures(s: &Session) -> (DVec3, DVec3, f64, DVec3) {
    assert_eq!(s.cx.build.shapes.len(), 1, "one solid per body");
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    let (lo, hi) = crate::body::bounds(solid).unwrap();
    let props = crate::measure::solid_properties(solid).unwrap();
    (lo, hi, props.volume, props.centroid)
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, 1e-6)
}

fn assert_box(s: &Session, lo: DVec3, hi: DVec3, volume: f64) {
    let (l, h, vol, _) = measures(s);
    assert!(
        near(l, lo) && near(h, hi),
        "box {l} .. {h}, expected {lo} .. {hi}"
    );
    assert!((vol - volume).abs() < 1e-6 * volume, "volume {vol}");
}

fn field(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn keys(s: &Session) -> Vec<&'static str> {
    s.dialog().unwrap().iter().map(|f| f.key).collect()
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

/// Clicks the face, edge or vertex called `name` of the body in the view.
fn click_named(s: &mut Session, name: &SubName) {
    let shape = &s.cx.build.shapes[0];
    let feature = shape.feature;
    let sub = shape.resolve(name).expect("the name resolves");
    s.click_sub(feature, sub, false);
}

/// The edge of the block along x on y = 0, z = 0 (bottom side / start cap).
fn bottom_front_edge(pad: FeatureId) -> SubName {
    let mut faces = vec![face(pad, Role::Side, 1), face(pad, Role::StartCap, 1)];
    faces.sort();
    SubName::Edge(faces.into())
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

#[test]
fn translation_by_direction_then_redefined_by_coordinates_with_undo_and_redo() {
    let (mut s, _) = block();
    let (_, _, _, cog) = measures(&s);
    assert!(near(cog, DVec3::new(20.0, 10.0, 5.0)));
    s.click_empty();
    assert!(s.run("part_translation"));
    // The dialog is open at once, with the mode row first and an empty box.
    assert_eq!(
        keys(&s),
        [
            "f_tr_mode",
            "f_transform_element",
            "f_tr_direction",
            "f_tr_distance"
        ]
    );
    // The Element row names the body that moves.
    assert_eq!(s.field_text("f_transform_element"), "PartBody");
    assert_eq!(s.request().pick, Some(SelFilter::Direction));
    assert_eq!(
        field(&s, "f_tr_direction"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    assert!(s.preview.is_none(), "nothing to preview yet");
    // An empty box is not an error; OK says what is missing.
    s.ok();
    assert_eq!(s.error, Some("err_no_direction"));
    assert!(s.active_id().is_some());
    // The xy plane: its normal, +z.
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert_eq!(
        field(&s, "f_tr_direction"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(xy)),
            active: true
        })
    );
    s.set_field("f_tr_distance", FieldValue::Length(25.0));
    assert!(s.preview.is_some(), "a live preview of the moved body");
    s.ok();
    assert_eq!(s.error, None);
    let tr = id_of(&s, "Translate.1");
    assert_eq!(s.cx.build.error(tr), None);
    assert_box(
        &s,
        DVec3::new(0.0, 0.0, 25.0),
        DVec3::new(40.0, 20.0, 35.0),
        BLOCK_VOLUME,
    );
    let (_, _, _, cog) = measures(&s);
    assert!(near(cog, DVec3::new(20.0, 10.0, 30.0)));
    // In the tree under the body, after the pad.
    assert_eq!(s.cx.doc.tree().last(), Some(&(tr, 2)));

    // Redefine: coordinates; only the X, Y, Z rows show.
    s.activate(tr);
    assert_eq!(s.active_id(), Some("part_translation"));
    s.set_field(
        "f_tr_mode",
        FieldValue::Choice {
            options: crate::commands::PART_TRANSLATION_MODES,
            selected: 2,
        },
    );
    assert_eq!(
        keys(&s),
        [
            "f_tr_mode",
            "f_transform_element",
            "f_tr_x",
            "f_tr_y",
            "f_tr_z"
        ]
    );
    assert_eq!(s.request().pick, None);
    s.set_field("f_tr_x", FieldValue::Length(5.0));
    s.set_field("f_tr_y", FieldValue::Length(-3.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_box(
        &s,
        DVec3::new(5.0, -3.0, 0.0),
        DVec3::new(45.0, 17.0, 10.0),
        BLOCK_VOLUME,
    );
    let Some(FeatureKind::Translation(t)) = s.cx.doc.feature(tr).map(|f| &f.kind) else {
        panic!("a translation");
    };
    assert_eq!(t.mode, TranslationMode::Coordinates);
    assert_eq!(t.direction, Some(Reference::Plane(xy)), "kept for later");

    assert!(s.run("undo"));
    assert_box(
        &s,
        DVec3::new(0.0, 0.0, 25.0),
        DVec3::new(40.0, 20.0, 35.0),
        BLOCK_VOLUME,
    );
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(tr).is_none());
    assert_box(&s, DVec3::ZERO, DVec3::new(40.0, 20.0, 10.0), BLOCK_VOLUME);
    assert!(s.run("redo"));
    assert!(s.run("redo"));
    assert_box(
        &s,
        DVec3::new(5.0, -3.0, 0.0),
        DVec3::new(45.0, 17.0, 10.0),
        BLOCK_VOLUME,
    );
}

#[test]
fn translation_along_an_edge_and_a_face_normal_selected_first() {
    let (mut s, pad) = block();
    // Selection first: the right side face (normal +x) is selected, then
    // the command takes it.
    let right = SubName::Face(face(pad, Role::Side, 2));
    click_named(&mut s, &right);
    assert!(s.run("part_translation"));
    assert_eq!(
        field(&s, "f_tr_direction"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Face(face(pad, Role::Side, 2))),
            active: true
        })
    );
    s.set_field("f_tr_distance", FieldValue::Length(7.0));
    s.ok();
    assert_box(
        &s,
        DVec3::new(7.0, 0.0, 0.0),
        DVec3::new(47.0, 20.0, 10.0),
        BLOCK_VOLUME,
    );
    // An edge along x: the direction runs from its start to its end, so the
    // block moves along +x or -x by 10.
    assert!(s.run("part_translation"));
    click_named(&mut s, &bottom_front_edge(pad));
    assert!(matches!(
        field(&s, "f_tr_direction"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Sub(_, SubRef::Edge(_))),
            ..
        })
    ));
    s.set_field("f_tr_distance", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let (lo, hi, vol, _) = measures(&s);
    assert!((vol - BLOCK_VOLUME).abs() < 1e-6 * BLOCK_VOLUME);
    assert!(
        (lo.x - 17.0).abs() < 1e-9 || (lo.x + 3.0).abs() < 1e-9,
        "{lo}"
    );
    assert!((hi.x - lo.x - 40.0).abs() < 1e-9 && lo.y.abs() < 1e-9 && lo.z.abs() < 1e-9);
}

#[test]
fn rotation_about_an_edge_a_sketch_line_and_a_cylinder_axis() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("part_rotation"));
    assert_eq!(
        keys(&s),
        [
            "f_rot_mode",
            "f_transform_element",
            "f_rot_axis",
            "f_rot_angle"
        ]
    );
    assert_eq!(s.request().pick, Some(SelFilter::Axis));
    // A plane gives no axis: the box does not take it.
    let xy = id_of(&s, "xy plane");
    assert!(!s.pickable(&SelItem::Feature(xy)));
    s.click(xy, false);
    assert_eq!(
        field(&s, "f_rot_axis"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    s.ok();
    assert_eq!(s.error, Some("err_no_rotation_axis"));
    // The edge along x at y = z = 0, a quarter turn: y and z extents swap.
    click_named(&mut s, &bottom_front_edge(pad));
    s.ok();
    assert_eq!(s.error, None);
    let (lo, hi, vol, _) = measures(&s);
    assert!((vol - BLOCK_VOLUME).abs() < 1e-6 * BLOCK_VOLUME);
    assert!(near(hi - lo, DVec3::new(40.0, 10.0, 20.0)), "{lo} .. {hi}");
    assert!(lo.x.abs() < 1e-9 && (lo.y.abs() < 1e-9 || hi.y.abs() < 1e-9));
    assert!(s.run("undo"));

    // A line of another sketch, x = 60 along +y: a half turn.
    let lines = sketch(&mut s, "xy plane", &[line(v(60.0, 0.0), v(60.0, 10.0))]);
    s.click_empty();
    assert!(s.run("part_rotation"));
    s.click_sketch_element(lines, ElementId(1), false);
    assert_eq!(
        field(&s, "f_rot_axis"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Element(lines, ElementId(1))),
            active: true
        })
    );
    s.set_field("f_rot_angle", FieldValue::Angle(PI));
    s.ok();
    assert_box(
        &s,
        DVec3::new(80.0, 0.0, -10.0),
        DVec3::new(120.0, 20.0, 0.0),
        BLOCK_VOLUME,
    );
    assert!(s.run("undo"));

    // A boss whose cylinder axis is x = 10, y = 10: a half turn about it.
    let _circle = sketch(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(10.0, 10.0),
            radius: 4.0,
        }],
    );
    let boss = pad_sketch(&mut s, 20.0);
    let (_, _, before, _) = measures(&s);
    assert!(s.run("part_rotation"));
    click_named(&mut s, &SubName::Face(face(boss, Role::Side, 1)));
    s.set_field("f_rot_angle", FieldValue::Angle(PI));
    s.ok();
    assert_eq!(s.error, None);
    assert_box(
        &s,
        DVec3::new(-20.0, 0.0, 0.0),
        DVec3::new(20.0, 20.0, 20.0),
        before,
    );
}

#[test]
fn symmetry_in_a_plane_about_a_vertex_and_about_a_line() {
    let (mut s, pad) = block();
    assert!(s.run("part_symmetry"));
    assert_eq!(
        keys(&s),
        ["f_sym_type", "f_transform_element", "f_sym_reference"]
    );
    assert_eq!(
        field(&s, "f_sym_type"),
        Some(FieldValue::Info("sym_type_none"))
    );
    s.ok();
    assert_eq!(s.error, Some("err_no_symmetry_reference"));
    // The yz plane: x -> -x.
    s.click(id_of(&s, "yz plane"), false);
    assert_eq!(
        field(&s, "f_sym_type"),
        Some(FieldValue::Info("sym_type_plane"))
    );
    s.ok();
    assert_box(
        &s,
        DVec3::new(-40.0, 0.0, 0.0),
        DVec3::new(0.0, 20.0, 10.0),
        BLOCK_VOLUME,
    );
    let (_, _, _, cog) = measures(&s);
    assert!(near(cog, DVec3::new(-20.0, 10.0, 5.0)));
    assert!(s.run("undo"));

    // The corner (40, 20, 10): everything doubles away from it.
    let corner = {
        let mut f = vec![
            face(pad, Role::Side, 2),
            face(pad, Role::Side, 3),
            face(pad, Role::EndCap, 1),
        ];
        f.sort();
        SubName::Vertex(f.into())
    };
    assert!(s.run("part_symmetry"));
    click_named(&mut s, &corner);
    assert_eq!(
        field(&s, "f_sym_type"),
        Some(FieldValue::Info("sym_type_point"))
    );
    s.ok();
    assert_box(
        &s,
        DVec3::new(40.0, 20.0, 10.0),
        DVec3::new(80.0, 40.0, 20.0),
        BLOCK_VOLUME,
    );
    assert!(s.run("undo"));

    // A sketch line y = -5 along x: a half turn about it.
    let lines = sketch(
        &mut s,
        "xy plane",
        &[
            line(v(0.0, -5.0), v(10.0, -5.0)),
            SketchEntity::Circle {
                center: v(80.0, 0.0),
                radius: 2.0,
            },
        ],
    );
    s.click_empty();
    assert!(s.run("part_symmetry"));
    // A circle is no symmetry element.
    let circle = SelItem::Element {
        sketch: lines,
        id: ElementId(2),
    };
    assert!(!s.pickable(&circle));
    s.click_sketch_element(lines, ElementId(1), false);
    assert_eq!(
        field(&s, "f_sym_type"),
        Some(FieldValue::Info("sym_type_line"))
    );
    s.ok();
    assert_box(
        &s,
        DVec3::new(0.0, -30.0, -10.0),
        DVec3::new(40.0, -10.0, 0.0),
        BLOCK_VOLUME,
    );
}

/// A pocket sketched on the top of the moved block lands on the moved
/// block, and follows when the translation changes.
#[test]
fn a_pocket_on_a_moved_body_lands_where_expected_and_follows_redefinition() {
    let (mut s, pad) = block();
    assert!(s.run("part_translation"));
    s.click(id_of(&s, "xy plane"), false);
    s.set_field("f_tr_distance", FieldValue::Length(25.0));
    s.ok();
    let tr = id_of(&s, "Translate.1");
    // The top face keeps its name: sketch on it.
    s.click_empty();
    assert!(s.run("sketch"));
    click_named(&mut s, &SubName::Face(face(pad, Role::EndCap, 1)));
    let top = s.cx.active_sketch.expect("the moved top face is a support");
    assert!((s.cx.sketch_plane(top).unwrap().origin.z - 35.0).abs() < 1e-9);
    s.cx.doc.sketch_mut(top).unwrap().add(SketchEntity::Circle {
        center: v(10.0, 5.0),
        radius: 4.0,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    let pocket = last(&s);
    assert_eq!(s.cx.build.error(pocket), None);
    let (lo, hi, vol, _) = measures(&s);
    assert!(near(lo, DVec3::new(0.0, 0.0, 25.0)) && near(hi, DVec3::new(40.0, 20.0, 35.0)));
    let hole = PI * 16.0 * 5.0;
    assert!((vol - (BLOCK_VOLUME - hole)).abs() < 1e-6 * BLOCK_VOLUME);
    // The floor of the pocket is at z = 30.
    let shape = &s.cx.build.shapes[0];
    let floor = shape.faces_of(pocket);
    assert!(!floor.is_empty());
    let floor_z: Vec<f64> = floor
        .iter()
        .filter_map(|&f| shape.solid.faces[f].plane())
        .map(|p| p.origin.z)
        .collect();
    assert!(
        floor_z.iter().any(|z| (z - 30.0).abs() < 1e-9),
        "{floor_z:?}"
    );

    // Move the block further: the sketch and the pocket follow.
    s.activate(tr);
    s.set_field("f_tr_distance", FieldValue::Length(40.0));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!((s.cx.sketch_plane(top).unwrap().origin.z - 50.0).abs() < 1e-9);
    let (lo, _, vol, _) = measures(&s);
    assert!(near(lo, DVec3::new(0.0, 0.0, 40.0)));
    assert!((vol - (BLOCK_VOLUME - hole)).abs() < 1e-6 * BLOCK_VOLUME);
}

#[test]
fn transformations_save_and_open() {
    let (mut s, pad) = block();
    assert!(s.run("part_rotation"));
    click_named(&mut s, &bottom_front_edge(pad));
    s.ok();
    assert!(s.run("part_symmetry"));
    s.click(id_of(&s, "zx plane"), false);
    s.ok();
    assert!(s.run("part_translation"));
    s.set_field(
        "f_tr_mode",
        FieldValue::Choice {
            options: crate::commands::PART_TRANSLATION_MODES,
            selected: 2,
        },
    );
    s.set_field("f_tr_z", FieldValue::Length(-2.5));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let before = measures(&s);
    let text = s.document_text();
    let mut back = Session::new();
    assert!(back.opened(&text, None));
    assert_eq!(back.cx.doc.state.features, s.cx.doc.state.features);
    assert!(back.cx.build.errors.is_empty());
    let after = measures(&back);
    assert!(near(before.0, after.0) && near(before.1, after.1));
    assert!((before.2 - after.2).abs() < 1e-9);
    // And redefinition works on the opened file.
    let rot = id_of(&back, "Rotate.1");
    back.activate(rot);
    assert!(matches!(
        field(&back, "f_rot_axis"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Sub(_, SubRef::Edge(_))),
            ..
        })
    ));
    back.ok();
    assert_eq!(back.error, None);
}

#[test]
fn failures_are_explained_in_words() {
    // No material yet: the dialog says so and OK is refused.
    let mut s = Session::new();
    assert!(s.run("part_translation"));
    s.click(id_of(&s, "xy plane"), false);
    assert_eq!(field(&s, "f_transform_state"), Some(FieldValue::Text));
    assert_eq!(
        s.field_text("f_transform_state"),
        crate::i18n::tr(s.lang, "err_transform_no_body")
    );
    s.ok();
    assert_eq!(s.error, Some("err_transform_no_body"));
    s.cancel();

    // A rotation about an edge whose sketch element is later replaced: the
    // rotation fails with a reason, the body stays as it was before it.
    let (mut s, pad) = block();
    assert!(s.run("part_rotation"));
    click_named(&mut s, &bottom_front_edge(pad));
    s.ok();
    let rot = last(&s);
    let sk = id_of(&s, "Sketch.1");
    s.cx.doc.checkpoint();
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    sketch.remove(ElementId(1));
    sketch.add(line(v(0.0, 0.0), v(40.0, 0.0)));
    s.cx.build = crate::build::build(&s.cx.doc);
    assert_eq!(s.cx.build.error(rot), Some("err_ref_missing"));
    assert_eq!(
        s.cx.build.error_text(crate::i18n::Lang::En, rot).as_deref(),
        Some("A referenced face, edge or vertex no longer exists, and no face took its place. Edit the feature and pick it again.")
    );
    assert_box(&s, DVec3::ZERO, DVec3::new(40.0, 20.0, 10.0), BLOCK_VOLUME);
    // Redefining it shows the reason in the dialog.
    s.activate(rot);
    assert_eq!(
        s.field_text("f_transform_state"),
        "A referenced face, edge or vertex no longer exists, and no face took its place. Edit the feature and pick it again."
    );
    s.cancel();

    // Deleting the pad deletes the rotation that refers to its edge.
    assert!(s.cx.doc.users_of(pad).contains(&rot));
}

/// The sample with transformations: the block
/// turned about an edge, mirrored in yz, moved up 5, turned half a turn
/// about a sketch line and moved by (100, 0, 0) ends where it was saved.
#[test]
fn the_sample_with_transformations_opens_with_the_body_in_place() {
    let mut s = Session::new();
    assert!(s.opened(
        include_str!("../../../kangal-core/tests/samples/transformations.kpart"),
        None
    ));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_box(
        &s,
        DVec3::new(60.0, -10.0, -25.0),
        DVec3::new(100.0, 0.0, -5.0),
        BLOCK_VOLUME,
    );
    let (_, _, _, cog) = measures(&s);
    assert!(near(cog, DVec3::new(80.0, -5.0, -15.0)));
}

/// A reference point by coordinates (in the body in work).
fn ref_point(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A reference line through two points.
fn ref_line(s: &mut Session, a: DVec3, b: DVec3) -> FeatureId {
    let (a, b) = (ref_point(s, a), ref_point(s, b));
    s.click_empty();
    assert!(s.run("ref_line"));
    s.click(a, false);
    s.click(b, false);
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn choose(s: &mut Session, key: &str, options: &'static [&'static str], selected: usize) {
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// The body's centre of gravity; checks that the volume is the block's.
fn cog(s: &Session) -> DVec3 {
    let (_, _, vol, cog) = measures(s);
    assert!(
        (vol - BLOCK_VOLUME).abs() < 1e-6 * BLOCK_VOLUME,
        "volume {vol}"
    );
    cog
}

/// The body moves by the vector from the start point to
/// the end point.
#[test]
fn translation_point_to_point_moves_from_the_start_to_the_end() {
    let (mut s, _) = block();
    let a = ref_point(&mut s, DVec3::ZERO);
    let b = ref_point(&mut s, DVec3::new(5.0, 7.0, 0.0));
    s.click_empty();
    assert!(s.run("part_translation"));
    choose(
        &mut s,
        "f_tr_mode",
        crate::commands::PART_TRANSLATION_MODES,
        1,
    );
    assert_eq!(
        keys(&s),
        ["f_tr_mode", "f_transform_element", "f_tr_start", "f_tr_end"]
    );
    assert_eq!(s.request().pick, Some(SelFilter::RefPoint));
    // Empty boxes: OK says what is missing.
    s.ok();
    assert_eq!(s.error, Some("err_no_tr_points"));
    s.click(a, false);
    // The end box is active next.
    assert!(matches!(
        field(&s, "f_tr_end"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    ));
    s.click(b, false);
    s.ok();
    assert_eq!(s.error, None);
    let tr = last(&s);
    assert!(near(cog(&s), DVec3::new(25.0, 17.0, 5.0)));
    match &s.cx.doc.feature(tr).unwrap().kind {
        FeatureKind::Translation(t) => {
            assert_eq!(t.mode, TranslationMode::PointToPoint);
            assert_eq!(t.points, vec![Reference::Plane(a), Reference::Plane(b)]);
        }
        other => panic!("{other:?}"),
    }
    // Saved and opened, it moves the same.
    let text = s.document_text();
    let mut back = Session::new();
    assert!(back.opened(&text, None));
    assert_eq!(back.cx.doc.state.features, s.cx.doc.state.features);
    assert!(near(cog(&back), DVec3::new(25.0, 17.0, 5.0)));

    // Redefined with the points swapped: the other way.
    s.activate(tr);
    for key in ["f_tr_end", "f_tr_start"] {
        s.set_field(
            key,
            FieldValue::Slot {
                filled: None,
                active: true,
            },
        );
    }
    s.click(b, false);
    s.click(a, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(near(cog(&s), DVec3::new(15.0, 3.0, 5.0)));
}

/// Three Points: the axis goes through the second point,
/// normal to the three; the angle is from the first to the third, right-handed
/// (less than a half turn).
#[test]
fn rotation_by_three_points_turns_about_the_second() {
    let cases = [
        // p1, p2, p3, the reference centre of gravity.
        (
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::ZERO,
            DVec3::new(0.0, 10.0, 0.0),
            DVec3::new(-10.0, 20.0, 5.0),
        ),
        (
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::ZERO,
            DVec3::new(10.0, 10.0, 0.0),
            DVec3::new(7.0710678, 21.2132034, 5.0),
        ),
        (
            DVec3::new(0.0, 10.0, 0.0),
            DVec3::ZERO,
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, -20.0, 5.0),
        ),
        (
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::ZERO,
            DVec3::new(0.0, 0.0, 10.0),
            DVec3::new(-5.0, 10.0, 20.0),
        ),
    ];
    for (p1, p2, p3, expected) in cases {
        let (mut s, _) = block();
        let points = [p1, p2, p3].map(|p| ref_point(&mut s, p));
        s.click_empty();
        assert!(s.run("part_rotation"));
        choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 2);
        assert_eq!(
            keys(&s),
            [
                "f_rot_mode",
                "f_transform_element",
                "f_rot_point1",
                "f_rot_point2",
                "f_rot_point3"
            ]
        );
        s.ok();
        assert_eq!(s.error, Some("err_no_rot_points"));
        for p in points {
            s.click(p, false);
        }
        s.ok();
        assert_eq!(s.error, None);
        let c = cog(&s);
        assert!(c.abs_diff_eq(expected, 1e-5), "{p1} {p2} {p3}: {c}");
    }
    // Points in a line give no axis: the dialog says so and stays open.
    let (mut s, _) = block();
    let points = [0.0, 5.0, 10.0].map(|x| ref_point(&mut s, DVec3::new(x, 0.0, 0.0)));
    s.click_empty();
    assert!(s.run("part_rotation"));
    choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 2);
    for p in points {
        s.click(p, false);
    }
    s.ok();
    assert!(s.error.is_some());
    assert_eq!(s.active_id(), Some("part_rotation"));
}

/// Axis-Two Elements: the turn about the axis that takes
/// the first element to the second, each seen in the plane normal to the axis
/// (a point from the axis, a plane by its normal).
#[test]
fn rotation_by_two_elements_takes_the_first_to_the_second() {
    for (first, second, expected) in [
        // Points about the z axis: a quarter turn.
        (
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(0.0, 10.0, 0.0),
            DVec3::new(-10.0, 20.0, 5.0),
        ),
        // Swapped: the other way.
        (
            DVec3::new(0.0, 10.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, -20.0, 5.0),
        ),
        // Off the plane normal to the axis: projected onto it.
        (
            DVec3::new(10.0, 0.0, 7.0),
            DVec3::new(0.0, 10.0, -3.0),
            DVec3::new(-10.0, 20.0, 5.0),
        ),
    ] {
        let (mut s, _) = block();
        let axis = ref_line(&mut s, DVec3::ZERO, DVec3::new(0.0, 0.0, 10.0));
        let (a, b) = (ref_point(&mut s, first), ref_point(&mut s, second));
        s.click_empty();
        assert!(s.run("part_rotation"));
        choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 1);
        assert_eq!(
            keys(&s),
            [
                "f_rot_mode",
                "f_transform_element",
                "f_rot_axis",
                "f_rot_first",
                "f_rot_second"
            ]
        );
        assert_eq!(s.request().pick, Some(SelFilter::Axis));
        s.click(axis, false);
        assert_eq!(s.request().pick, Some(SelFilter::RotationElement));
        s.click(a, false);
        s.click(b, false);
        s.ok();
        assert_eq!(s.error, None);
        let c = cog(&s);
        assert!(c.abs_diff_eq(expected, 1e-6), "{first} {second}: {c}");
    }
    // Planes: the zx plane's normal (0, 1, 0) to the yz plane's (1, 0, 0),
    // a quarter turn back.
    let (mut s, _) = block();
    let axis = ref_line(&mut s, DVec3::ZERO, DVec3::new(0.0, 0.0, 10.0));
    s.click_empty();
    assert!(s.run("part_rotation"));
    choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 1);
    s.click(axis, false);
    s.click(id_of(&s, "zx plane"), false);
    s.click(id_of(&s, "yz plane"), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(cog(&s).abs_diff_eq(DVec3::new(10.0, -20.0, 5.0), 1e-6));
    // The axis offset to x = 5: the turn is about it.
    let (mut s, _) = block();
    let axis = ref_line(
        &mut s,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(5.0, 0.0, 10.0),
    );
    let a = ref_point(&mut s, DVec3::new(15.0, 0.0, 0.0));
    let b = ref_point(&mut s, DVec3::new(5.0, 10.0, 0.0));
    s.click_empty();
    assert!(s.run("part_rotation"));
    choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 1);
    s.click(axis, false);
    s.click(a, false);
    s.click(b, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(cog(&s).abs_diff_eq(DVec3::new(-5.0, 15.0, 5.0), 1e-6));
}
