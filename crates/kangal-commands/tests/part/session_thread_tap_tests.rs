// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thread/Tap (docs/design/thread_tap.md), driven through the session like
//! a user: an M10 thread on a stud from its end face, an M6 tap in a hole
//! down its whole depth, the size list filtered by the support, a
//! left-hand thread up to a plane, the refusals in words, parameters, undo
//! / redo, save / open, redefine, Delete, an upstream edit and patterns
//! that carry a tap to every copy of its hole.

use crate::command::{FieldValue, Pick, SelFilter};
use crate::doc::{FeatureId, FeatureKind, ThreadBottom, ThreadStandard, ThreadTap};
use crate::naming::{FaceName, Role, SubName};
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

/// A sketch on the xy plane with `curves`, then `command` (pad or pocket)
/// with these fields and OK. Returns the feature.
fn extrude(
    s: &mut Session,
    curves: &[SketchEntity],
    command: &str,
    fields: &[(&str, FieldValue)],
) -> FeatureId {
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
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

fn rect(a: DVec2, b: DVec2) -> Vec<SketchEntity> {
    let p = [a, v(b.x, a.y), b, v(a.x, b.y)];
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

fn circle(x: f64, y: f64, radius: f64) -> Vec<SketchEntity> {
    vec![SketchEntity::Circle {
        center: v(x, y),
        radius,
    }]
}

/// A 40 x 20 x 10 block (z 0..10) with a stud of diameter 10 at (20, 10),
/// padded 25 from the xy plane: 15 above the block's top. Returns the
/// session, the block and the stud.
fn studded_block() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    let block = extrude(
        &mut s,
        &rect(v(0.0, 0.0), v(40.0, 20.0)),
        "pad",
        &[("f_length", FieldValue::Length(10.0))],
    );
    let stud = extrude(
        &mut s,
        &circle(20.0, 10.0, 5.0),
        "pad",
        &[("f_length", FieldValue::Length(25.0))],
    );
    (s, block, stud)
}

/// A 40 x 20 x 10 block below the xy plane (z -10..0) with a blind hole of
/// diameter 5 at (20, 10), 6 deep from its top. Returns the session, the
/// block and the pocket.
fn drilled_block() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    let block = extrude(
        &mut s,
        &rect(v(0.0, 0.0), v(40.0, 20.0)),
        "pad",
        &[
            ("f_length", FieldValue::Length(10.0)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    let hole = extrude(
        &mut s,
        &circle(20.0, 10.0, 2.5),
        "pocket",
        &[("f_length", FieldValue::Length(6.0))],
    );
    (s, block, hole)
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

fn click(s: &mut Session, name: FaceName) {
    let name = SubName::Face(name);
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&name).expect("the name resolves");
    let feature = shape.owner(&name);
    s.click_sub(feature, sub, false);
}

fn row(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

fn standard(i: usize) -> FieldValue {
    choice(crate::commands::hole::THREAD_STANDARDS, i)
}

fn bottom(b: ThreadBottom) -> FieldValue {
    let i = ThreadBottom::ALL.iter().position(|x| *x == b).unwrap();
    choice(crate::commands::thread_tap::THREAD_BOTTOMS, i)
}

fn reading(s: &Session, key: &str) -> f64 {
    match row(s, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn data(s: &Session, id: FeatureId) -> ThreadTap {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::ThreadTap(x) => x.clone(),
        k => panic!("not a thread: {k:?}"),
    }
}

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let solid = &s.cx.build.shapes[0].solid;
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn close(got: f64, expected: f64) {
    assert!(
        (got - expected).abs() <= 1e-6 * expected.abs().max(1.0),
        "{got} vs {expected}"
    );
}

/// The block and the stud above it.
fn studded_volume() -> f64 {
    8000.0 + std::f64::consts::PI * 25.0 * 15.0
}

/// Runs Thread/Tap on the stud: its side and its end face, then `fields`.
fn thread_stud(s: &mut Session, stud: FeatureId, fields: &[(&str, FieldValue)]) {
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(s, face(stud, Role::Side, 1));
    click(s, face(stud, Role::EndCap, 1));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
}

#[test]
fn the_dialog_opens_empty_and_waits_for_a_lateral_face() {
    let (mut s, ..) = studded_block();
    let features = s.cx.doc.state.features.len();
    s.click_empty();
    assert!(s.run("thread_tap"));
    // The dialog opens at once with its boxes empty: not an error.
    assert_eq!(s.active_id(), Some("thread_tap"));
    assert_eq!(s.error, None);
    assert_eq!(s.request().pick, Some(SelFilter::Face));
    assert_eq!(
        s.prompt(),
        "Select the cylindrical face to thread (the lateral face)"
    );
    let rows: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert_eq!(
        rows,
        [
            "f_thread_tap_geometric",
            "f_thread_tap_lateral",
            // More faces for the same thread.
            "f_thread_tap_more",
            "f_thread_tap_limit",
            "f_reversed",
            "f_thread_tap_type",
            "f_thread_tap_numerical",
            "f_thread_standard",
            "f_thread_tap_diameter",
            "f_thread_tap_bottom",
            "f_thread_tap_depth",
            "f_thread_tap_pitch",
            "f_thread_tap_hand",
        ]
    );
    assert_eq!(
        row(&s, "f_thread_tap_lateral"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    assert_eq!(
        row(&s, "f_thread_tap_type"),
        Some(FieldValue::Info("thread_tap_type_none"))
    );
    assert!(s.overlay().curves.is_empty());
    // OK says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_no_lateral"));
    assert_eq!(s.active_id(), Some("thread_tap"));
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), features);
}

#[test]
fn an_m10_shaft_thread_from_its_end_face() {
    let (mut s, block, stud) = studded_block();
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(&mut s, face(stud, Role::Side, 1));
    // The face is the outside of the stud: a thread; the limit comes next.
    assert_eq!(
        row(&s, "f_thread_tap_type"),
        Some(FieldValue::Info("thread_tap_type_thread"))
    );
    close(reading(&s, "f_thread_tap_support_diameter"), 10.0);
    close(reading(&s, "f_thread_tap_support_height"), 15.0);
    assert_eq!(s.request().pick, Some(SelFilter::Plane));
    // A planar face cannot be the lateral face; a side of the block is no
    // limit either (not square to the axis).
    click(&mut s, face(block, Role::Side, 1));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_limit_square"));
    click(&mut s, face(block, Role::Side, 1));
    click(&mut s, face(stud, Role::EndCap, 1));
    let limit = row(&s, "f_thread_tap_limit");
    assert!(
        matches!(
            limit,
            Some(FieldValue::Slot {
                filled: Some(Pick::Face(_)),
                ..
            })
        ),
        "{limit:?} {:?}",
        s.field_text("f_thread_tap_state")
    );
    // Metric thick pitch: the stud of 10 carries M10 only.
    s.set_field("f_thread_standard", standard(1));
    assert_eq!(row(&s, "f_thread_size"), Some(choice(&["M10"], 0)));
    close(
        match row(&s, "f_thread_tap_diameter") {
            Some(FieldValue::Length(d)) => d,
            other => panic!("{other:?}"),
        },
        10.0 - 1.226869 * 1.5,
    );
    assert_eq!(row(&s, "f_thread_tap_pitch"), Some(FieldValue::Length(1.5)));
    s.set_field("f_thread_tap_depth", FieldValue::Length(12.0));
    // The preview draws the thread.
    assert!(!s.overlay().curves.is_empty());
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Thread.1");
    assert_eq!(s.cx.build.error(id), None);
    // The solid does not change.
    close(volume(&s), studded_volume());
    let t = s.cx.build.thread(id).expect("the thread is resolved");
    assert!(!t.tap);
    assert_eq!(t.size, Some("M10"));
    close(t.support_diameter, 10.0);
    close(t.support_height, 15.0);
    close(t.depth, 12.0);
    close(t.pitch, 1.5);
    // From the end face (z = 25) down the stud.
    assert!((t.origin - DVec3::new(20.0, 10.0, 25.0)).length() < 1e-9);
    assert!((t.direction - DVec3::NEG_Z).length() < 1e-9);
    assert!((t.end() - DVec3::new(20.0, 10.0, 13.0)).length() < 1e-9);
    assert!(!t.lines.is_empty());
    // The helix lies on the stud between the end face and the depth.
    for [a, b] in &t.lines {
        for p in [a, b] {
            assert!(p.z >= 13.0 - 1e-9 && p.z <= 25.0 + 1e-9, "{p}");
        }
    }
    let x = data(&s, id);
    assert_eq!(x.standard, ThreadStandard::MetricCoarse);
    assert_eq!(x.bottom, ThreadBottom::Dimension);
    assert!(!x.left_handed && !x.reversed);
    // In the tree, in the body.
    assert!(s.cx.doc.tree().iter().any(|r| r.0 == id));
}

#[test]
fn an_m6_tapped_hole_down_its_support_depth() {
    let (mut s, block, hole) = drilled_block();
    let before = volume(&s);
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(&mut s, face(hole, Role::Side, 1));
    assert_eq!(
        row(&s, "f_thread_tap_type"),
        Some(FieldValue::Info("thread_tap_type_tap"))
    );
    close(reading(&s, "f_thread_tap_support_diameter"), 5.0);
    close(reading(&s, "f_thread_tap_support_height"), 6.0);
    // The top of the block, around the hole.
    click(&mut s, face(block, Role::StartCap, 1));
    s.set_field("f_thread_standard", standard(1));
    // A hole of 5 is the tap drill of M6.
    assert_eq!(row(&s, "f_thread_size"), Some(choice(&["M6"], 0)));
    assert_eq!(
        row(&s, "f_thread_tap_diameter"),
        Some(FieldValue::Length(6.0))
    );
    assert_eq!(row(&s, "f_thread_tap_pitch"), Some(FieldValue::Length(1.0)));
    s.set_field("f_thread_tap_bottom", bottom(ThreadBottom::SupportDepth));
    // Support Depth: no depth to type.
    assert_eq!(row(&s, "f_thread_tap_depth"), None);
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(volume(&s), before);
    let t = s.cx.build.thread(id).unwrap();
    assert!(t.tap);
    assert_eq!(t.size, Some("M6"));
    close(t.depth, 6.0);
    close(t.diameter, 6.0);
    assert!((t.direction - DVec3::NEG_Z).length() < 1e-9);
    assert!((t.end() - DVec3::new(20.0, 10.0, -6.0)).length() < 1e-9);
    assert_eq!(data(&s, id).bottom, ThreadBottom::SupportDepth);
}

#[test]
fn the_standard_lists_only_sizes_that_fit_the_support() {
    let (mut s, _, stud) = studded_block();
    thread_stud(&mut s, stud, &[]);
    // Thin pitch on a stud of 10: the two fine M10s, the size nearest the
    // support first.
    s.set_field("f_thread_standard", standard(2));
    assert_eq!(
        row(&s, "f_thread_size"),
        Some(choice(&["M10x1.25", "M10x1"], 0))
    );
    s.set_field("f_thread_size", choice(&["M10x1.25", "M10x1"], 1));
    assert_eq!(row(&s, "f_thread_tap_pitch"), Some(FieldValue::Length(1.0)));
    close(
        match row(&s, "f_thread_tap_diameter") {
            Some(FieldValue::Length(d)) => d,
            other => panic!("{other:?}"),
        },
        10.0 - 1.226869,
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.thread(last(&s)).unwrap().size, Some("M10x1"));
    // Typing a diameter leaves the table.
    let id = last(&s);
    s.activate(id);
    s.set_field("f_thread_tap_diameter", FieldValue::Length(8.5));
    assert_eq!(row(&s, "f_thread_standard"), Some(standard(0)));
    assert_eq!(row(&s, "f_thread_size"), None);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.thread(id).unwrap().size, None);
    assert_eq!(data(&s, id).standard, ThreadStandard::Custom);
}

#[test]
fn a_left_hand_thread_up_to_a_plane() {
    let (mut s, block, stud) = studded_block();
    thread_stud(
        &mut s,
        stud,
        &[
            ("f_thread_tap_diameter", FieldValue::Length(8.0)),
            ("f_thread_tap_pitch", FieldValue::Length(1.25)),
            (
                "f_thread_tap_hand",
                choice(crate::commands::thread_tap::THREAD_HANDS, 1),
            ),
            ("f_thread_tap_bottom", bottom(ThreadBottom::UpToPlane)),
        ],
    );
    // Up-To-Plane: the plane box is active and waits.
    assert_eq!(
        row(&s, "f_thread_tap_bottom_limit"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_no_bottom_limit"));
    // The top of the block, where the stud starts.
    click(&mut s, face(block, Role::EndCap, 1));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let t = s.cx.build.thread(id).unwrap();
    assert!(t.left_handed);
    close(t.depth, 15.0);
    close(t.pitch, 1.25);
    let x = data(&s, id);
    assert!(x.left_handed);
    assert_eq!(x.bottom, ThreadBottom::UpToPlane);
    assert!(x.bottom_limit.is_some());
    // The left hand turns the helix the other way: the first segment goes
    // the opposite way round the axis to a right-hand one.
    let turn = |t: &crate::thread_tap::ThreadGeometry| {
        let [a, b] = t.lines[0];
        let c = DVec3::new(20.0, 10.0, a.z);
        (a - c).cross(b - c).z
    };
    let left = turn(t);
    s.activate(id);
    s.set_field(
        "f_thread_tap_hand",
        choice(crate::commands::thread_tap::THREAD_HANDS, 0),
    );
    s.ok();
    let right = turn(s.cx.build.thread(id).unwrap());
    assert!(left * right < 0.0, "{left} {right}");
}

#[test]
fn a_thread_that_cannot_be_made_is_refused_in_words() {
    let (mut s, block, stud) = studded_block();
    let features = s.cx.doc.state.features.len();
    // A planar face is not a lateral face: the pick is refused with a
    // reason and the box stays empty.
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(&mut s, face(block, Role::EndCap, 1));
    let note = s.field_text("f_thread_tap_state");
    assert!(note.contains("cylindrical"), "{note}");
    assert_eq!(
        row(&s, "f_thread_tap_lateral"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    s.cancel();

    // Deeper than the support.
    thread_stud(
        &mut s,
        stud,
        &[
            ("f_thread_tap_diameter", FieldValue::Length(8.0)),
            ("f_thread_tap_depth", FieldValue::Length(20.0)),
        ],
    );
    assert!(s.overlay().curves.is_empty());
    let note = s.field_text("f_thread_tap_state");
    assert!(note.contains("more than the support height"), "{note}");
    assert!(note.contains("15"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_too_deep"));
    // A thread diameter not smaller than the support.
    s.set_field("f_thread_tap_depth", FieldValue::Length(10.0));
    s.set_field("f_thread_tap_diameter", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_thread_diameter"));
    // A pitch of 0.
    s.set_field("f_thread_tap_diameter", FieldValue::Length(8.0));
    s.set_field("f_thread_tap_pitch", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_pitch"));
    // Reverse Direction leaves the stud through its end face.
    s.set_field("f_thread_tap_pitch", FieldValue::Length(1.5));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_direction"));
    s.set_field("f_reversed", FieldValue::Bool(false));
    // A limit plane that does not bound the stud: the xy plane is at the
    // bottom of the block, below the stud's face.
    s.set_field(
        "f_thread_tap_limit",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_limit_bound"));
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), features);

    // A tap smaller than its hole.
    let (mut s, block, hole) = drilled_block();
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(&mut s, face(hole, Role::Side, 1));
    click(&mut s, face(block, Role::StartCap, 1));
    s.set_field("f_thread_tap_diameter", FieldValue::Length(4.0));
    s.set_field("f_thread_tap_depth", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_tap_diameter"));
    // A tap of 6 (No Standard) is larger than the hole: made.
    s.set_field("f_thread_tap_diameter", FieldValue::Length(6.0));
    s.ok();
    assert_eq!(s.error, None);
}

/// With no standard the Thread Diameter starts from the support (a tap above
/// the hole, a thread inside the shaft) until a value is typed; a typed tap
/// that does not go into the hole is refused.
#[test]
fn a_thread_with_no_standard_starts_from_its_support_and_notes_a_misfit() {
    // The 5 mm hole is the tap drill of M6.
    let (mut s, block, hole) = drilled_block();
    s.click_empty();
    assert!(s.run("thread_tap"));
    assert_eq!(row(&s, "f_thread_standard"), Some(standard(0)));
    click(&mut s, face(hole, Role::Side, 1));
    click(&mut s, face(block, Role::StartCap, 1));
    assert_eq!(
        row(&s, "f_thread_tap_diameter"),
        Some(FieldValue::Length(6.0))
    );
    assert_eq!(row(&s, "f_thread_tap_pitch"), Some(FieldValue::Length(1.0)));
    s.set_field("f_thread_tap_depth", FieldValue::Length(5.0));
    assert_eq!(row(&s, "f_thread_tap_state"), None, "it fits: no note");
    // Typed: far larger than the hole. The value stays, OK refuses it.
    s.set_field("f_thread_tap_diameter", FieldValue::Length(10.0));
    assert_eq!(
        row(&s, "f_thread_tap_diameter"),
        Some(FieldValue::Length(10.0))
    );
    let note = s.field_text("f_thread_tap_state");
    assert!(note.contains("hole 5 mm, tap drill 9 mm"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_thread_hole_too_narrow"));
    // One size too large by a little is only noted.
    s.set_field("f_thread_tap_diameter", FieldValue::Length(6.2));
    let note = s.field_text("f_thread_tap_state");
    assert!(note.contains("too large for the hole"), "{note}");
    s.ok();
    assert_eq!(s.error, None);

    // The 10 mm stud: M10, its minor diameter.
    let (mut s, _, stud) = studded_block();
    thread_stud(&mut s, stud, &[]);
    let minor = crate::thread::METRIC_COARSE[9].minor_external();
    assert_eq!(
        row(&s, "f_thread_tap_diameter"),
        Some(FieldValue::Length(minor))
    );
    assert_eq!(row(&s, "f_thread_tap_state"), None);
    // A thread far smaller than the shaft is noted too.
    s.set_field("f_thread_tap_diameter", FieldValue::Length(4.0));
    let note = s.field_text("f_thread_tap_state");
    assert!(note.contains("too small for the shaft"), "{note}");
}

#[test]
fn the_thread_parameters_take_formulas() {
    let (mut s, _, stud) = studded_block();
    s.add_parameter(ParamKind::Length, Some("L"), Some("10"))
        .unwrap();
    thread_stud(
        &mut s,
        stud,
        &[("f_thread_tap_diameter", FieldValue::Length(8.0))],
    );
    s.set_field_formula("f_thread_tap_depth", "=L").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let p = ParamRef::feature(id, "Depth".to_owned());
    assert_eq!(s.cx.doc.formula_of(&p).as_deref(), Some("L"));
    close(s.cx.build.thread(id).unwrap().depth, 10.0);
    let l = s.resolve_param("L").unwrap();
    s.set_parameter(&l, "14").unwrap();
    close(s.cx.build.thread(id).unwrap().depth, 14.0);
    // Too deep through the formula: the thread reports it.
    s.set_parameter(&l, "18").unwrap();
    assert_eq!(s.cx.build.error(id), Some("err_thread_tap_too_deep"));
    // Diameter and Pitch are parameters too.
    let d = ParamRef::feature(id, "Diameter".to_owned());
    s.set_parameter(&d, "7").unwrap();
    assert_eq!(data(&s, id).diameter, 7.0);
    let pitch = ParamRef::feature(id, "Pitch".to_owned());
    s.set_parameter(&pitch, "1").unwrap();
    assert_eq!(data(&s, id).pitch, 1.0);
}

#[test]
fn undo_redo_save_open_redefine_and_delete() {
    let (mut s, _, stud) = studded_block();
    thread_stud(
        &mut s,
        stud,
        &[
            ("f_thread_standard", standard(1)),
            ("f_thread_tap_depth", FieldValue::Length(12.0)),
        ],
    );
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.cx.build.thread(id).is_none());
    assert!(s.run("redo"));
    assert_eq!(s.cx.build.thread(id).unwrap().size, Some("M10"));

    // Save and open: the same thread.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(data(&t, id), data(&s, id));
    let (a, b) = (
        t.cx.build.thread(id).unwrap(),
        s.cx.build.thread(id).unwrap(),
    );
    assert_eq!(a.size, b.size);
    close(a.depth, b.depth);
    assert_eq!(a.lines.len(), b.lines.len());

    // Redefinition: the dialog holds the values and the faces.
    let features = s.cx.doc.state.features.len();
    s.activate(id);
    assert_eq!(s.active_id(), Some("thread_tap"));
    assert_eq!(
        row(&s, "f_thread_tap_depth"),
        Some(FieldValue::Length(12.0))
    );
    assert_eq!(row(&s, "f_thread_size"), Some(choice(&["M10"], 0)));
    assert!(matches!(
        row(&s, "f_thread_tap_lateral"),
        Some(FieldValue::Slot {
            filled: Some(_),
            ..
        })
    ));
    s.set_field("f_thread_tap_depth", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    close(s.cx.build.thread(id).unwrap().depth, 8.0);
    assert_eq!(
        s.cx.doc.state.features.len(),
        features,
        "redefined, not added"
    );
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_thread_tap_depth", FieldValue::Length(3.0));
    s.cancel();
    assert_eq!(data(&s, id).depth, 8.0);
    // Delete takes it away; undo brings it back.
    s.click_empty();
    s.click(id, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(id).is_none());
    close(volume(&s), studded_volume());
    assert!(s.run("undo"));
    close(s.cx.build.thread(id).unwrap().depth, 8.0);
}

#[test]
fn the_thread_follows_an_upstream_edit() {
    let (mut s, _, stud) = studded_block();
    thread_stud(
        &mut s,
        stud,
        &[
            ("f_thread_standard", standard(1)),
            ("f_thread_tap_bottom", bottom(ThreadBottom::SupportDepth)),
        ],
    );
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(s.cx.build.thread(id).unwrap().depth, 15.0);
    // The stud made taller: the thread follows its faces by name, down the
    // whole support from the new end face.
    s.activate(stud);
    s.set_field("f_length", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(id), None);
    let t = s.cx.build.thread(id).unwrap();
    close(t.depth, 20.0);
    close(t.origin.z, 30.0);

    // With a typed depth of 12 a shorter stud (8 above the block) is too
    // short: the thread reports it in words.
    s.activate(id);
    s.set_field("f_thread_tap_bottom", bottom(ThreadBottom::Dimension));
    s.set_field("f_thread_tap_depth", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, None);
    s.activate(stud);
    s.set_field("f_length", FieldValue::Length(18.0));
    s.ok();
    assert_eq!(s.cx.build.error(id), Some("err_thread_tap_too_deep"));
    // The solid is not affected by the broken thread.
    assert_eq!(s.cx.build.shapes.len(), 1);
}

/// A flange (disc of radius 40, z -10..0) with a blind hole of diameter 5
/// at (30, 0), 6 deep, tapped M6 down its whole depth. Returns the
/// session, the disc, the hole and the thread.
fn tapped_flange() -> (Session, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    let disc = extrude(
        &mut s,
        &circle(0.0, 0.0, 40.0),
        "pad",
        &[
            ("f_length", FieldValue::Length(10.0)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    let hole = extrude(
        &mut s,
        &circle(30.0, 0.0, 2.5),
        "pocket",
        &[("f_length", FieldValue::Length(6.0))],
    );
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(&mut s, face(hole, Role::Side, 1));
    click(&mut s, face(disc, Role::StartCap, 1));
    s.set_field("f_thread_standard", standard(1));
    s.set_field("f_thread_tap_bottom", bottom(ThreadBottom::SupportDepth));
    s.ok();
    assert_eq!(s.error, None);
    let thread = last(&s);
    (s, disc, hole, thread)
}

/// Circular Pattern of `objects` (selected first) about the disc's rim,
/// four instances in a complete crown.
fn crown_of_four(s: &mut Session, disc: FeatureId, objects: &[FeatureId]) -> FeatureId {
    s.click_empty();
    for (i, o) in objects.iter().enumerate() {
        s.click(*o, i > 0);
    }
    assert!(s.run("circ_pattern"));
    click(s, face(disc, Role::Side, 1));
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: crate::commands::ANGULAR_MODES,
            selected: crate::doc::AngularMode::ALL
                .iter()
                .position(|x| *x == crate::doc::AngularMode::CompleteCrown)
                .unwrap(),
        },
    );
    s.set_field(
        "f_cp_instances",
        FieldValue::Integer {
            value: 4,
            min: 1,
            max: 1000,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The starts of the copies of `thread`, by instance number.
fn copy_starts(s: &Session, thread: FeatureId) -> Vec<(u32, DVec3)> {
    let mut starts: Vec<(u32, DVec3)> =
        s.cx.build
            .copies_of_thread(thread)
            .map(|c| (c.number, c.geometry.origin))
            .collect();
    starts.sort_by_key(|c| c.0);
    starts
}

/// Each copy of the tapped hole carries the tap at its own place, on the face
/// the copy of the hole has.
fn assert_four_taps(s: &Session, pattern: FeatureId, thread: FeatureId) {
    let starts = copy_starts(s, thread);
    let expected = [
        (2, DVec3::new(0.0, 30.0, 0.0)),
        (3, DVec3::new(-30.0, 0.0, 0.0)),
        (4, DVec3::new(0.0, -30.0, 0.0)),
    ];
    assert_eq!(starts.len(), 3, "{starts:?}");
    for ((n, got), (m, want)) in starts.iter().zip(expected) {
        assert_eq!(*n, m);
        assert!((*got - want).length() < 1e-9, "#{n}: {got} vs {want}");
    }
    for c in s.cx.build.copies_of_thread(thread) {
        assert_eq!(c.pattern, pattern);
        assert!(c.geometry.tap);
        assert_eq!(c.geometry.size, Some("M6"));
        assert!((c.geometry.direction - DVec3::NEG_Z).length() < 1e-9);
        let face = c.face.expect("the copy's face is in the body");
        assert_eq!(face.instance.map(|i| i.number), Some(c.number));
        let shape = &s.cx.build.shapes[0];
        assert!(shape.resolve(&SubName::Face(face)).is_ok());
        assert_eq!(s.cx.build.thread_copy_on(&face), Some(c));
    }
}

#[test]
fn a_pattern_of_a_tapped_hole_carries_the_tap_to_every_copy() {
    let (mut s, disc, hole, thread) = tapped_flange();
    let pattern = crown_of_four(&mut s, disc, &[hole]);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_four_taps(&s, pattern, thread);
    // Saved and opened again: the same copies (nothing new is stored).
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_four_taps(&t, pattern, thread);
    // Undo the pattern: no copies left.
    assert!(s.run("undo"));
    assert_eq!(s.cx.build.copies_of_thread(thread).count(), 0);
}

#[test]
fn a_thread_is_a_pattern_object_that_brings_its_hole() {
    let (mut s, disc, hole, thread) = tapped_flange();
    let before = volume(&s);
    // The thread alone: the hole is copied with it.
    let pattern = crown_of_four(&mut s, disc, &[thread]);
    assert_four_taps(&s, pattern, thread);
    let hole_volume = std::f64::consts::PI * 2.5 * 2.5 * 6.0;
    close(volume(&s), before - 3.0 * hole_volume);
    // The hole and its thread: the same, the hole copied once.
    assert!(s.run("undo"));
    let pattern = crown_of_four(&mut s, disc, &[hole, thread]);
    assert_four_taps(&s, pattern, thread);
    close(volume(&s), before - 3.0 * hole_volume);
}

#[test]
fn a_thread_on_a_copy_of_a_hole_is_not_a_pattern_object() {
    let (mut s, disc, hole, _) = tapped_flange();
    let pattern = crown_of_four(&mut s, disc, &[hole]);
    // A tap on the second copy of the hole.
    s.click_empty();
    assert!(s.run("thread_tap"));
    click(&mut s, face(hole, Role::Side, 1).copied(pattern, 2));
    click(&mut s, face(disc, Role::StartCap, 1));
    s.set_field("f_thread_standard", standard(1));
    s.set_field("f_thread_tap_bottom", bottom(ThreadBottom::SupportDepth));
    s.ok();
    assert_eq!(s.error, None);
    let on_copy = last(&s);
    s.click_empty();
    s.click(on_copy, false);
    assert!(s.run("rect_pattern"));
    s.click_frame(
        crate::reference::FrameRef::origin(crate::reference::FramePart::X),
        false,
    );
    s.ok();
    assert_eq!(s.error, Some("err_pattern_object_thread"));
    s.cancel();
}

/// A whole part: the studded block with an M10 thread
/// 12 deep from the stud's end face, and the drilled block's M6 tap is
/// left to the session tests.
fn whole_part() -> Session {
    let (mut s, _, stud) = studded_block();
    thread_stud(
        &mut s,
        stud,
        &[
            ("f_thread_standard", standard(1)),
            ("f_thread_tap_depth", FieldValue::Length(12.0)),
        ],
    );
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_saved_part_keeps_its_thread() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    close(volume(&s), studded_volume());
    let id = last(&s);
    let thread = s.cx.build.thread(id).expect("the thread");
    assert_eq!(thread.size, Some("M10"));
    close(thread.depth, 12.0);
}

/// Measure Between on the tapped flange's crown of holes, axis to axis. A third
/// pick replaces the second element (the second box keeps taking picks,
/// one element measured against others in turn), and the boxes always name the
/// two elements the reading is between, faces of the pattern's copies included.
#[test]
fn a_third_measure_pick_replaces_the_second_box_and_the_boxes_name_what_is_measured() {
    let (mut s, disc, hole, _thread) = tapped_flange();
    let pattern = crown_of_four(&mut s, disc, &[hole]);
    s.click_empty();
    assert!(s.run("measure_between"));
    for key in ["f_m_selection_1", "f_m_selection_2"] {
        s.set_field(
            key,
            FieldValue::Choice {
                options: crate::measure::Selection::OPTIONS,
                selected: 1,
            },
        );
    }
    let boxes = |s: &Session| -> Vec<Option<String>> {
        ["f_m_first", "f_m_second"]
            .iter()
            .map(|k| match row(s, k) {
                Some(FieldValue::Slot { filled, .. }) => filled.map(|p| s.pick_name(&p)),
                other => panic!("{k}: {other:?}"),
            })
            .collect()
    };
    let side = face(hole, Role::Side, 1);
    click(&mut s, side);
    click(&mut s, side.copied(pattern, 2));
    let first = boxes(&s);
    assert!(first.iter().all(Option::is_some), "{first:?}");
    close(reading(&s, "f_m_distance"), 30.0 * 2f64.sqrt());
    // The third pick: the opposite hole replaces the second element.
    click(&mut s, side.copied(pattern, 3));
    let third = boxes(&s);
    assert_eq!(third[0], first[0], "the first box keeps its element");
    assert!(
        third[1]
            .as_ref()
            .is_some_and(|n| n != first[1].as_ref().unwrap()),
        "{third:?}"
    );
    close(reading(&s, "f_m_distance"), 60.0);
    // Emptying a box takes the reading away with it.
    s.set_field(
        "f_m_second",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(boxes(&s)[1], None);
    assert!(row(&s, "f_m_distance").is_none());
    s.cancel();
}

/// The end face of a chamfered stud is a limit. A limit plane is taken that
/// does not touch the threaded cylinder when only free space or a chamfer lies
/// between: the thread starts on the end face, its depth counts from there,
/// Support Depth reaches the far end of the cylinder and the helix stays on the
/// cylinder. A plane with material between (the block's bottom below the stud)
/// is still refused.
#[test]
fn the_end_face_of_a_chamfered_stud_is_a_limit() {
    let (mut s, _block, stud) = studded_block();
    // A 1 mm chamfer on the stud's top edge: its side now ends at z = 24.
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    let mut faces = vec![face(stud, Role::EndCap, 1), face(stud, Role::Side, 1)];
    faces.sort();
    let edge = SubName::Edge(faces.into());
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&edge).expect("the top edge");
    let owner = shape.feature;
    s.click_sub(owner, sub, false);
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    thread_stud(
        &mut s,
        stud,
        &[
            ("f_thread_tap_diameter", FieldValue::Length(8.0)),
            ("f_thread_tap_pitch", FieldValue::Length(1.25)),
        ],
    );
    let note = s.field_text("f_thread_tap_state");
    s.set_field("f_thread_tap_bottom", bottom(ThreadBottom::SupportDepth));
    s.ok();
    assert_eq!(s.error, None, "{note}");
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    let t = s.cx.build.thread(id).expect("resolved");
    // From the end face (z = 25) down to the block (z = 10).
    assert!((t.origin - DVec3::new(20.0, 10.0, 25.0)).length() < 1e-9);
    assert!((t.direction - DVec3::NEG_Z).length() < 1e-9);
    close(t.lead_in, 1.0);
    close(t.support_height, 14.0);
    close(t.depth, 15.0);
    // The helix lies on the cylinder only (z 10..24); the thread circle
    // on the end face.
    let helix = &t.lines[..t.lines.len() - 2 * 48];
    for [a, b] in helix {
        for p in [a, b] {
            assert!(p.z >= 10.0 - 1e-9 && p.z <= 24.0 + 1e-9, "{p}");
        }
    }
    // A depth that does not reach the cylinder, and one past its end.
    s.activate(id);
    s.set_field("f_thread_tap_bottom", bottom(ThreadBottom::Dimension));
    s.set_field("f_thread_tap_depth", FieldValue::Length(0.5));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_short_of_face"));
    s.set_field("f_thread_tap_depth", FieldValue::Length(15.5));
    s.ok();
    assert_eq!(s.error, Some("err_thread_tap_too_deep"));
    s.set_field("f_thread_tap_depth", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, None);
    close(s.cx.build.thread(id).unwrap().depth, 12.0);
}
