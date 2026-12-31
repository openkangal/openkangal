// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stiffener (docs/design/stiffener.md), driven through the session like a
//! user: a diagonal rib in the corner of an L bracket (From Side), a cross
//! rib down into a box cavity (From Top), the thickness options, the
//! refusals in words, undo / redo, save / open, redefine and a pattern of
//! a stiffener.

use crate::command::{FieldValue, Pick, SelFilter};
use crate::doc::{FeatureId, FeatureKind, Stiffener, StiffenerMode};
use crate::naming::{FaceName, Role};
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::{DVec2, DVec3};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

fn polygon(p: &[DVec2]) -> Vec<SketchEntity> {
    (0..p.len())
        .map(|i| line(p[i], p[(i + 1) % p.len()]))
        .collect()
}

fn rect(a: DVec2, b: DVec2) -> Vec<SketchEntity> {
    polygon(&[a, v(b.x, a.y), b, v(a.x, b.y)])
}

/// A sketch on the xy plane with `curves` (element ids 1, 2, ...), left at
/// once: it stays selected for the next command.
fn sketch(s: &mut Session, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

/// Runs `command` on the sketch just made with these fields, then OK.
fn extrude(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) -> FeatureId {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

/// An L bracket 20 deep (z from -10 to 10): a base 40 long and a wall 40
/// high (along y), both 5 thick. Volume 7500.
fn bracket() -> Session {
    let mut s = Session::new();
    sketch(
        &mut s,
        &polygon(&[
            v(0.0, 0.0),
            v(40.0, 0.0),
            v(40.0, 5.0),
            v(5.0, 5.0),
            v(5.0, 40.0),
            v(0.0, 40.0),
        ]),
    );
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(10.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    close(volume(&s), 7500.0);
    s
}

/// A 60 x 40 x 20 box below the xy plane (z from -20 to 0) with a 50 x 30
/// cavity 15 deep open at z = 0. Volume 25500.
fn cavity_box() -> Session {
    let mut s = Session::new();
    sketch(&mut s, &rect(v(0.0, 0.0), v(60.0, 40.0)));
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(20.0)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    sketch(&mut s, &rect(v(5.0, 5.0), v(55.0, 35.0)));
    extrude(&mut s, "pocket", &[("f_length", FieldValue::Length(15.0))]);
    close(volume(&s), 25500.0);
    s
}

fn from_top() -> FieldValue {
    FieldValue::Choice {
        options: crate::commands::STIFFENER_MODES,
        selected: 1,
    }
}

/// Runs Stiffener on the sketch just made with these fields, then OK.
fn stiffener(s: &mut Session, fields: &[(&str, FieldValue)]) -> FeatureId {
    extrude(s, "stiffener", fields)
}

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn bounds(s: &Session) -> (DVec3, DVec3) {
    crate::body::bounds(&s.cx.build.shapes[0].solid).unwrap()
}

fn close(got: f64, expected: f64) {
    assert!(
        (got - expected).abs() <= 1e-6 * expected.abs().max(1.0),
        "{got} vs {expected}"
    );
}

fn row(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn data(s: &Session, id: FeatureId) -> Stiffener {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Stiffener(x) => x.clone(),
        k => panic!("not a stiffener: {k:?}"),
    }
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

/// The diagonal across the bracket's inner corner, short of both walls:
/// prolonged it meets them at (5, 30) and (30, 5).
fn diagonal() -> Vec<SketchEntity> {
    vec![line(v(10.0, 25.0), v(25.0, 10.0))]
}

/// The triangle between the diagonal and the inner faces of the bracket.
const CORNER: f64 = 25.0 * 25.0 / 2.0;

#[test]
fn the_dialog_opens_empty_and_waits_for_a_profile() {
    let mut s = bracket();
    s.click_empty();
    assert!(s.run("stiffener"));
    // The dialog opens at once with its profile box empty: not an error.
    assert_eq!(s.active_id(), Some("stiffener"));
    assert_eq!(s.error, None);
    assert_eq!(s.request().pick, Some(SelFilter::Sketch));
    assert_eq!(s.prompt(), "Select the sketch of the stiffener's profile");
    assert_eq!(
        row(&s, "f_stiffener_mode"),
        Some(FieldValue::Choice {
            options: crate::commands::STIFFENER_MODES,
            selected: 0
        })
    );
    assert_eq!(
        row(&s, "f_stiffener_thickness1"),
        Some(FieldValue::Length(1.0))
    );
    // Neutral Fiber is on: the second thickness has no say.
    assert_eq!(row(&s, "f_stiffener_neutral"), Some(FieldValue::Bool(true)));
    assert_eq!(row(&s, "f_stiffener_thickness2"), None);
    assert_eq!(
        row(&s, "f_profile"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    assert!(s.preview.is_none());
    assert_eq!(row(&s, "f_stiffener_state"), None);
    // OK says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_no_profile"));
    assert_eq!(s.active_id(), Some("stiffener"));
    // Unchecking Neutral Fiber shows the second thickness.
    s.set_field("f_stiffener_neutral", FieldValue::Bool(false));
    assert_eq!(
        row(&s, "f_stiffener_thickness2"),
        Some(FieldValue::Length(1.0))
    );
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), 6);
}

#[test]
fn a_diagonal_rib_from_the_side_fills_the_corner_of_a_bracket() {
    let mut s = bracket();
    let profile = sketch(&mut s, &diagonal());
    assert!(s.run("stiffener"));
    // The sketch just left is the profile.
    assert_eq!(
        row(&s, "f_profile"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(profile)),
            active: true
        })
    );
    assert_eq!(s.prompt(), "Set the mode and thickness; then OK");
    s.set_field("f_stiffener_thickness1", FieldValue::Length(2.0));
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Stiffener.1");
    assert_eq!(s.cx.build.error(id), None);
    // The prolonged diagonal stops at the walls; 2 thick about z = 0.
    close(volume(&s), 7500.0 + CORNER * 2.0);
    // The consumed sketch is hidden.
    assert!(s.cx.doc.feature(profile).unwrap().hidden);
    // Its face on the profile and its two flat faces have stable names.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces.contains(&face(id, Role::Side, 1)), "{faces:?}");
    assert!(faces.contains(&face(id, Role::StartCap, 1)), "{faces:?}");
    assert!(faces.contains(&face(id, Role::EndCap, 1)), "{faces:?}");
    // In the tree after the bracket, in the body.
    let rows = s.cx.doc.tree();
    assert!(rows.iter().any(|r| r.0 == id));
}

#[test]
fn neutral_fiber_and_the_two_reverse_directions() {
    let mut s = bracket();
    sketch(&mut s, &diagonal());
    // Off the neutral fiber: 3 along the sketch normal (+z), 1 against it.
    let id = stiffener(
        &mut s,
        &[
            ("f_stiffener_neutral", FieldValue::Bool(false)),
            ("f_stiffener_thickness1", FieldValue::Length(3.0)),
            ("f_stiffener_thickness2", FieldValue::Length(1.0)),
        ],
    );
    close(volume(&s), 7500.0 + CORNER * 4.0);
    // The rib is inside the bracket's depth: the bounds are the bracket's.
    let (lo, hi) = bounds(&s);
    close(lo.z, -10.0);
    close(hi.z, 10.0);
    // Reverse direction (thickness) swaps the sides: the faces swap too.
    let faces_before = s.cx.build.shapes[0].faces.clone();
    s.activate(id);
    s.set_field("f_stiffener_reverse_thickness", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 7500.0 + CORNER * 4.0);
    assert!(data(&s, id).reverse_thickness);
    assert_eq!(
        faces_before.len(),
        s.cx.build.shapes[0].faces.len(),
        "the same faces"
    );
    // Reverse direction (depth) sweeps away from the corner: there the
    // profile runs past the part, which is refused in words.
    s.activate(id);
    s.set_field("f_stiffener_reverse_depth", FieldValue::Bool(true));
    assert!(s.preview.is_none());
    let note = s.field_text("f_stiffener_state");
    assert!(note.contains("no material"), "{note}");
    s.ok();
    assert!(
        matches!(
            s.error,
            Some("err_stiffener_through" | "err_stiffener_no_material")
        ),
        "{:?}",
        s.error
    );
    s.cancel();
    assert!(!data(&s, id).reverse_depth);
}

#[test]
fn a_cross_rib_from_the_top_fills_a_box_cavity_down_to_its_floor() {
    let mut s = cavity_box();
    // Two lines crossing in the cavity, each short of its walls.
    sketch(
        &mut s,
        &[
            line(v(10.0, 20.0), v(50.0, 20.0)),
            line(v(30.0, 10.0), v(30.0, 30.0)),
        ],
    );
    let id = stiffener(
        &mut s,
        &[
            ("f_stiffener_mode", from_top()),
            ("f_stiffener_thickness1", FieldValue::Length(2.0)),
        ],
    );
    assert_eq!(s.cx.build.error(id), None);
    assert_eq!(data(&s, id).mode, StiffenerMode::FromTop);
    // 50 x 2 and 30 x 2 less their 2 x 2 crossing, from the top (z = 0)
    // down to the floor (z = -15).
    let rib = (50.0 * 2.0 + 30.0 * 2.0 - 4.0) * 15.0;
    close(volume(&s), 25500.0 + rib);
    let (lo, hi) = bounds(&s);
    close(lo.z, -20.0);
    close(hi.z, 0.0);
    // The two sides of each element have names; its top joins the top of
    // the box's rim (one plane).
    let faces = &s.cx.build.shapes[0].faces;
    for e in [1, 2] {
        assert!(
            faces
                .iter()
                .any(|f| f.feature == id && f.role == Role::Side && f.element == ElementId(e)),
            "{faces:?}"
        );
        assert!(
            faces
                .iter()
                .any(|f| f.feature == id && f.role == Role::OtherSide && f.element == ElementId(e)),
            "{faces:?}"
        );
    }
    // Reverse direction (depth) points up out of the box: nothing there.
    s.activate(id);
    s.set_field("f_stiffener_reverse_depth", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_no_material"));
    s.cancel();
}

#[test]
fn the_thickness_is_a_parameter_and_follows_a_formula() {
    let mut s = cavity_box();
    s.add_parameter(ParamKind::Length, Some("T"), Some("2"))
        .unwrap();
    sketch(&mut s, &[line(v(10.0, 20.0), v(50.0, 20.0))]);
    assert!(s.run("stiffener"));
    s.set_field("f_stiffener_mode", from_top());
    s.set_field_formula("f_stiffener_thickness1", "=T").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let p = ParamRef::feature(id, "Thickness1".to_owned());
    assert_eq!(s.cx.doc.formula_of(&p).as_deref(), Some("T"));
    close(volume(&s), 25500.0 + 50.0 * 2.0 * 15.0);
    let t = s.resolve_param("T").unwrap();
    s.set_parameter(&t, "4").unwrap();
    close(volume(&s), 25500.0 + 50.0 * 4.0 * 15.0);
}

#[test]
fn undo_redo_save_open_and_redefine() {
    let mut s = bracket();
    sketch(&mut s, &diagonal());
    let id = stiffener(
        &mut s,
        &[("f_stiffener_thickness1", FieldValue::Length(2.0))],
    );
    let with = 7500.0 + CORNER * 2.0;
    close(volume(&s), with);
    // One undo step, the hidden sketch with it.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    close(volume(&s), 7500.0);
    assert!(s.run("redo"));
    close(volume(&s), with);

    // Save and open: the same stiffener, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(data(&t, id), data(&s, id));
    close(volume(&t), with);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition: the dialog holds the values.
    let features = s.cx.doc.state.features.len();
    s.activate(id);
    assert_eq!(s.active_id(), Some("stiffener"));
    assert_eq!(
        row(&s, "f_stiffener_thickness1"),
        Some(FieldValue::Length(2.0))
    );
    s.set_field("f_stiffener_thickness1", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 7500.0 + CORNER * 4.0);
    assert_eq!(
        s.cx.doc.state.features.len(),
        features,
        "redefined, not added"
    );
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_stiffener_thickness1", FieldValue::Length(1.0));
    s.cancel();
    assert_eq!(data(&s, id).thickness1, 4.0);
    // Delete takes it away; undo brings it back.
    s.click(id, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(id).is_none());
    close(volume(&s), 7500.0);
    assert!(s.run("undo"));
    close(volume(&s), 7500.0 + CORNER * 4.0);
}

/// A From Top profile sketched on the outer face of the floor lies in the
/// material. From Top extrudes from the sketch plane until it meets the
/// material, so the message says where the sketch belongs instead of "meets no
/// material".
#[test]
fn a_profile_sketched_in_the_material_is_refused_with_where_to_sketch() {
    let mut s = cavity_box();
    let body = s.cx.build.shapes[0].feature;
    let bottom = (0..s.cx.build.shapes[0].solid.faces.len())
        .find(|&f| {
            s.cx.build.shapes[0].solid.faces[f]
                .plane()
                .is_some_and(|p| p.normal().abs_diff_eq(-DVec3::Z, 1e-12))
        })
        .unwrap();
    s.click_empty();
    assert!(s.run("sketch"));
    s.click_sub(body, crate::naming::SubRef::Face(bottom), false);
    let id = s.cx.active_sketch.expect("the floor was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    let at = |x: f64, y: f64| plane.project(DVec3::new(x, y, -20.0));
    s.cx.doc
        .sketch_mut(id)
        .unwrap()
        .add(line(at(10.0, 20.0), at(50.0, 20.0)));
    assert!(s.run("exit_sketch"));
    assert!(s.run("stiffener"));
    s.set_field("f_stiffener_mode", from_top());
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_in_material"));
    let note = s.field_text("f_stiffener_state");
    assert!(
        note.contains("sketch the stiffener where its top is"),
        "{note}"
    );
    s.cancel();
}

/// A From Side profile drawn inside the material is refused with a message
/// about From Side (where to draw its profile), not with the From Top advice
/// about the sketch plane.
#[test]
fn a_from_side_profile_in_the_material_is_refused_with_from_side_words() {
    let mut s = bracket();
    // Inside the base (y from 0 to 5), in the sketch plane z = 0.
    sketch(&mut s, &[line(v(10.0, 2.0), v(30.0, 2.0))]);
    assert!(s.run("stiffener"));
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_in_material_side"));
    let note = s.field_text("f_stiffener_state");
    assert!(note.contains("From Side fills"), "{note}");
    assert!(!note.contains("From Top"), "{note}");
    s.cancel();
}

#[test]
fn a_stiffener_that_cannot_be_made_is_refused_in_words() {
    let mut s = cavity_box();
    // Thickness 0.
    sketch(&mut s, &[line(v(10.0, 20.0), v(50.0, 20.0))]);
    assert!(s.run("stiffener"));
    s.set_field("f_stiffener_mode", from_top());
    s.set_field("f_stiffener_thickness1", FieldValue::Length(0.0));
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_thickness"));
    assert_eq!(s.active_id(), Some("stiffener"));
    let features = s.cx.doc.state.features.len();
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), features);

    // A profile beside the part: it meets no material.
    sketch(&mut s, &[line(v(10.0, 100.0), v(50.0, 100.0))]);
    assert!(s.run("stiffener"));
    s.set_field("f_stiffener_mode", from_top());
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_no_material"));
    let note = s.field_text("f_stiffener_state");
    assert!(note.contains("meets no material"), "{note}");
    s.cancel();

    // A profile running out of the cavity over the rim and past the box.
    sketch(&mut s, &[line(v(30.0, 20.0), v(80.0, 20.0))]);
    assert!(s.run("stiffener"));
    s.set_field("f_stiffener_mode", from_top());
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_through"));
    s.cancel();

    // A thick rib on a tight arc crosses itself.
    sketch(
        &mut s,
        &[SketchEntity::Arc {
            center: v(30.0, 20.0),
            start: v(32.0, 20.0),
            end: v(28.0, 20.0),
        }],
    );
    assert!(s.run("stiffener"));
    s.set_field("f_stiffener_mode", from_top());
    s.set_field("f_stiffener_thickness1", FieldValue::Length(6.0));
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_self"));
    s.cancel();

    // A sketch with only a point has nothing to make a stiffener from.
    sketch(&mut s, &[SketchEntity::Point { p: v(30.0, 20.0) }]);
    assert!(s.run("stiffener"));
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_empty"));
    s.cancel();

    // No body: refused, the dialog says why.
    let mut s = Session::new();
    sketch(&mut s, &[line(v(0.0, 0.0), v(10.0, 0.0))]);
    assert!(s.run("stiffener"));
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_no_body"));
    s.cancel();
}

#[test]
fn an_upstream_edit_is_followed() {
    let mut s = bracket();
    let pad = s.cx.doc.state.features[5].id;
    assert!(matches!(
        s.cx.doc.feature(pad).unwrap().kind,
        FeatureKind::Pad(_)
    ));
    sketch(&mut s, &diagonal());
    let id = stiffener(&mut s, &[]);
    close(volume(&s), 7500.0 + CORNER);
    // The bracket made thinner (z from -5 to 5): the rib stays in it.
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), 3750.0 + CORNER);
}

#[test]
fn a_rectangular_pattern_copies_a_stiffener() {
    let mut s = cavity_box();
    sketch(&mut s, &[line(v(10.0, 12.0), v(50.0, 12.0))]);
    let rib = stiffener(
        &mut s,
        &[
            ("f_stiffener_mode", from_top()),
            ("f_stiffener_thickness1", FieldValue::Length(2.0)),
        ],
    );
    close(volume(&s), 25500.0 + 1500.0);
    s.click(rib, false);
    assert!(s.run("rect_pattern"));
    s.click_frame(
        crate::reference::FrameRef::origin(crate::reference::FramePart::Y),
        false,
    );
    assert!(matches!(
        row(&s, "f_pat_objects"),
        Some(FieldValue::Slot { filled: Some(Pick::Feature(m)), .. }) if m == rib
    ));
    s.set_field(
        "f_pat_instances1",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 1000,
        },
    );
    s.set_field("f_pat_spacing1", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None, "the pattern of the stiffener was refused");
    // Three ribs across the cavity, at y = 12, 20 and 28.
    close(volume(&s), 25500.0 + 3.0 * 1500.0);
}

/// A whole part: the cavity box with a cross rib From
/// Top, 2 thick about its profile.
fn whole_part() -> Session {
    let mut s = cavity_box();
    sketch(
        &mut s,
        &[
            line(v(10.0, 20.0), v(50.0, 20.0)),
            line(v(30.0, 10.0), v(30.0, 30.0)),
        ],
    );
    stiffener(
        &mut s,
        &[
            ("f_stiffener_mode", from_top()),
            ("f_stiffener_thickness1", FieldValue::Length(2.0)),
        ],
    );
    s
}

#[test]
fn a_saved_part_keeps_its_stiffener() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    close(volume(&s), 25500.0 + (50.0 * 2.0 + 30.0 * 2.0 - 4.0) * 15.0);
}

/// A shaft (flange Ø130 × 12, hub Ø60 up to z = 45, R5 round at the hub's root)
/// with a stiffener 4 thick about the zx plane, from the hub at z = 40 down to
/// the flange top at r = 58.
fn shaft_with_rib() -> (Session, FeatureId) {
    use crate::sketch::ElementRole;
    let mut s = Session::new();
    let plane = |s: &Session, name: &str| {
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap()
            .id
    };
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane(&s, "yz plane"), false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in [
        line(v(0.0, 0.0), v(65.0, 0.0)),
        line(v(65.0, 0.0), v(65.0, 12.0)),
        line(v(65.0, 12.0), v(35.0, 12.0)),
        SketchEntity::Arc {
            center: v(35.0, 17.0),
            start: v(30.0, 17.0),
            end: v(35.0, 12.0),
        },
        line(v(30.0, 17.0), v(30.0, 45.0)),
        line(v(30.0, 45.0), v(0.0, 45.0)),
        line(v(0.0, 45.0), v(0.0, 0.0)),
    ] {
        sk.add(c);
    }
    let axis = sk.add(line(v(0.0, -10.0), v(0.0, 60.0)));
    sk.set_role(axis, ElementRole::Axis);
    assert!(s.run("exit_sketch"));
    assert!(s.run("shaft"));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane(&s, "zx plane"), false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    sk.add(line(v(40.0, 30.0), v(12.0, 58.0)));
    assert!(s.run("exit_sketch"));
    let rib = stiffener(
        &mut s,
        &[
            ("f_stiffener_thickness1", FieldValue::Length(4.0)),
            ("f_stiffener_neutral", FieldValue::Bool(true)),
        ],
    );
    (s, rib)
}

fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let inner: f64 = (1..n)
        .map(|k| f(a + h * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    (f(a) + f(b) + inner) * h / 3.0
}

/// The stiffener's top edge (top face against the start face, y =
/// -2) runs from the flange top at x = 58 up into the hub. Edge Fillet R2 and
/// Chamfer 1 both run out on the hub cylinder.
#[test]
fn the_top_edge_of_a_stiffener_at_a_hub_takes_a_fillet_and_a_chamfer() {
    use crate::naming::SubName;
    let sqrt2 = 2f64.sqrt();
    let hub = |u: f64| (900.0 - (u - 2.0) * (u - 2.0)).sqrt();
    // Fillet R2: the section between the round and the corner, at angle
    // φ, sits u in from the side and v below the top; each such point runs
    // along the edge from the hub to the flange top (x = 58 − √2·v).
    let f = 2.0;
    let rounded = simpson(
        |phi: f64| {
            let u = f - f * phi.cos();
            let v = f - f * phi.sin();
            (sqrt2 * (58.0 - hub(u)) * v - v * v) * f * phi.sin()
        },
        0.0,
        std::f64::consts::FRAC_PI_2,
        400,
    );
    // Chamfer 1: the triangle u + v ≤ 1 run along the same way.
    let chamfered = simpson(
        |u| sqrt2 * (58.0 - hub(u)) * (1.0 - u) - (1.0 - u) * (1.0 - u),
        0.0,
        1.0,
        200,
    );
    for (command, key, value, removed) in [
        ("edge_fillet", "f_fillet_radius", f, rounded),
        ("edge_chamfer", "f_chamfer_length1", 1.0, chamfered),
    ] {
        let (mut s, rib) = shaft_with_rib();
        let before = volume(&s);
        let mut names = vec![face(rib, Role::Side, 1), face(rib, Role::StartCap, 1)];
        names.sort();
        let shape = &s.cx.build.shapes[0];
        let sub = shape
            .resolve(&SubName::Edge(names.into()))
            .expect("the top edge");
        let owner = shape.feature;
        s.click_empty();
        s.click_sub(owner, sub, false);
        assert!(s.run(command));
        s.set_field(key, FieldValue::Length(value));
        s.ok();
        assert_eq!(s.error, None, "{command}");
        let after = volume(&s);
        // The whole part (about 2.6e5) is integrated to a few parts in 1e9.
        assert!(
            (before - after - removed).abs() <= 1e-8 * before,
            "{command}: {} vs {removed}",
            before - after
        );
    }
}

/// One edge of the stiffener on the hub takes a fillet of its own, which ends
/// on the faces that close the edge.
#[test]
fn one_edge_of_a_stiffener_on_the_hub_takes_a_fillet() {
    use crate::naming::SubName;
    let (mut s, rib) = shaft_with_rib();
    let shaft =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "Shaft.1")
            .unwrap()
            .id;
    let mut names = vec![face(rib, Role::Side, 1), face(shaft, Role::Side, 5)];
    names.sort();
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&SubName::Edge(names.into())).expect("edge");
    let owner = shape.feature;
    let before = volume(&s);
    s.click_empty();
    s.click_sub(owner, sub, false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    // The slope (45°) meets the hub along 4 mm: a corner of 135° open to
    // the outside, r²(tan(π/8) − π/8) of it filled.
    let added = volume(&s) - before;
    let section = (std::f64::consts::PI / 8.0).tan() - std::f64::consts::PI / 8.0;
    assert!((added - 4.0 * section).abs() < 2e-3, "{added}");
}

/// A boolean's reason in a message carries no kernel numbers and no kernel
/// wording ("inconsistent classification" on a chamfer): a phrase of the text
/// table, for every kind of refusal.
#[test]
fn a_boolean_reason_has_no_kernel_face_numbers() {
    use crate::i18n::{tr, Lang};
    use kangal_kernel::boolean::{BooleanError, FaceRef, Operand};
    let face = FaceRef {
        operand: Operand::A,
        face: 25,
    };
    let e = BooleanError::Classification {
        face,
        what: "inconsistent classification (an intersection was missed)",
    };
    // The kernel's own words have the number: what the message must not have.
    assert!(e.to_string().contains("face 25 of the first body"));
    let reason = tr(Lang::En, crate::body::boolean_reason(&e));
    assert_eq!(reason, "where the faces meet was not found completely");
    for e in [
        e,
        BooleanError::Imprint {
            face,
            what: "face walk entered a cycle twice",
        },
        BooleanError::Touching { a: 1, b: 2 },
        BooleanError::Assembly {
            what: "faces around a non-manifold edge cannot be paired",
        },
        BooleanError::InvalidResult(Vec::new()),
    ] {
        let key = crate::body::boolean_reason(&e);
        let text = tr(Lang::En, key);
        assert_ne!(text, key, "{key} is in the text table");
        assert!(!text.contains("face 25") && !text.contains("classification"));
    }
}

/// Both top edges of the 4 mm stiffener. At R1.9 each fillet removes what the
/// one-edge test above computes (the sides lie symmetric about y = 0 and the
/// sections, 1.9 in from each side, do not meet). At R2 they meet in a line and
/// use up the face between them, at R2.1 they would run through each other
/// across the top face: refused, with that reason in words.
#[test]
fn both_top_edges_of_a_stiffener_take_a_fillet_up_to_the_full_round() {
    use crate::naming::SubName;
    let sqrt2 = 2f64.sqrt();
    let hub = |u: f64| (900.0 - (u - 2.0) * (u - 2.0)).sqrt();
    let one_edge = |f: f64| {
        simpson(
            |phi: f64| {
                let u = f - f * phi.cos();
                let v = f - f * phi.sin();
                (sqrt2 * (58.0 - hub(u)) * v - v * v) * f * phi.sin()
            },
            0.0,
            std::f64::consts::FRAC_PI_2,
            400,
        )
    };
    for r in [1.9, 2.0, 2.1] {
        let (mut s, rib) = shaft_with_rib();
        let before = volume(&s);
        let shape = &s.cx.build.shapes[0];
        let owner = shape.feature;
        let subs: Vec<_> = [Role::StartCap, Role::EndCap]
            .into_iter()
            .map(|role| {
                let mut names = vec![face(rib, Role::Side, 1), face(rib, role, 1)];
                names.sort();
                shape
                    .resolve(&SubName::Edge(names.into()))
                    .expect("a top edge")
            })
            .collect();
        s.click_empty();
        for sub in subs {
            s.click_sub(owner, sub, true);
        }
        assert!(s.run("edge_fillet"));
        s.set_field("f_fillet_radius", FieldValue::Length(r));
        s.ok();
        if r <= 2.0 {
            assert_eq!(s.error, None);
            let removed = 2.0 * one_edge(r);
            let after = volume(&s);
            assert!(
                (before - after - removed).abs() <= 1e-8 * before,
                "{} vs {removed}",
                before - after
            );
        } else {
            assert_eq!(s.error, Some("err_fillet_fit"));
            let words = s.field_text("f_fillet_state");
            assert!(
                words.contains("Stiffener.1\\Side.1: the fillets of two selected edges meet"),
                "{words}"
            );
        }
    }
}

/// In a cavity of 50 x 30 and 15 deep (docs/design/stiffener.md §8).
#[test]
fn ribs_that_lean_and_are_rounded_have_the_volume_of_the_formula() {
    let cross = [
        line(v(10.0, 20.0), v(50.0, 20.0)),
        line(v(30.0, 10.0), v(30.0, 30.0)),
    ];
    let lean = 1f64.to_radians();
    let (deep, foot) = (15.0, 3.0);
    let top = foot - 2.0 * deep * lean.tan();
    let held_at_foot = FieldValue::Choice {
        options: &["stiffener_held_top", "stiffener_held_foot"],
        selected: 1,
    };
    let leaning = [
        ("f_stiffener_mode", from_top()),
        ("f_stiffener_thickness1", FieldValue::Length(foot)),
        ("f_stiffener_lean", FieldValue::Angle(lean)),
        ("f_stiffener_held", held_at_foot),
    ];
    // The integral of w (50 + 30) - w^2 over the depth.
    let mut s = cavity_box();
    sketch(&mut s, &cross);
    stiffener(&mut s, &leaning);
    let squares = (foot * foot + foot * top + top * top) / 3.0;
    let net = deep * (0.5 * (foot + top) * 80.0 - squares);
    close(volume(&s), 25500.0 + net);

    // One rib, its foot rounded on both sides.
    let mut s = cavity_box();
    sketch(&mut s, &cross[..1]);
    assert!(s.run("stiffener"));
    for (key, value) in leaning.clone() {
        s.set_field(key, value);
    }
    s.set_field("f_stiffener_foot", FieldValue::Length(1.0));
    let told = s.field_text("f_stiffener_told");
    assert!(told.contains("2.4") && told.contains('%'), "{told}");
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let a = 91f64.to_radians();
    let round = 1.0 / (0.5 * a).tan() - 0.5 * (std::f64::consts::PI - a);
    let rib = 0.5 * (foot + top) * deep * 50.0;
    close(volume(&s), 25500.0 + rib + 2.0 * round * 50.0);
    // Written, read and opened again it is the same.
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(data(&t, id), data(&s, id));

    // So much lean leaves nothing of the top.
    s.activate(id);
    s.set_field("f_stiffener_lean", FieldValue::Angle(0.12));
    s.ok();
    assert_eq!(s.error, Some("err_stiffener_lean_thin"));
}
