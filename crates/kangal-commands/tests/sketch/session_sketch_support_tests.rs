// SPDX-License-Identifier: AGPL-3.0-or-later
//! Change Sketch Support (docs/design/sketch-support.md): a boss sketch moved
//! from the xy plane to an offset reference plane, to a face of the base pad
//! and back; the cycle and order refusals; undo, redo, save and open; the empty
//! dialog.

use crate::command::{FieldValue, Pick, SelItem};
use crate::commands::REF_PLANE_TYPES;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::Support;
use glam::DVec2;

const RUN: &str = "change_sketch_support";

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

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes.iter().map(|b| b.mesh.volume()).sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * b.abs().max(1.0)
}

/// The highest point of the part.
fn top(s: &Session) -> f64 {
    s.cx.build
        .shapes
        .iter()
        .filter_map(|b| b.mesh.bounds())
        .map(|(_, hi)| hi.z)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// A rectangle sketch on the plane feature `on`, padded `length`.
fn block_on(s: &mut Session, on: FeatureId, a: DVec2, b: DVec2, length: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    assert!(s.cx.active_sketch.is_some(), "the support was accepted");
    assert!(s.run("rectangle"));
    s.point(a, 0.0);
    s.point(b, 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The face of the part's solid facing +z at height `z`, as the view
/// reports a click on it.
fn up_face_at(s: &Session, z: f64) -> (FeatureId, SubRef) {
    for b in &s.cx.build.shapes {
        for (i, f) in b.solid.faces.iter().enumerate() {
            if let Some(p) = f.plane() {
                if p.x.cross(p.y).z > 0.99 && (p.origin.z - z).abs() < 1e-9 {
                    return (b.feature, SubRef::Face(i));
                }
            }
        }
    }
    panic!("no face up at z = {z}");
}

/// Base 60 x 40 x 30 (Pad.1); a 10 x 10 boss (Sketch.2 on xy, Pad.2,
/// length 30, inside the base); a lug 20 x 20 x 10 over the base's +x side
/// (Pad.3); then a geometrical set with Plane.1, the xy plane offset 20.
const BASE: f64 = 60.0 * 40.0 * 30.0;
const LUG: f64 = 10.0 * 20.0 * 10.0;
const BOSS: f64 = 10.0 * 10.0;

struct Part {
    s: Session,
    boss_sketch: FeatureId,
    boss: FeatureId,
    plane: FeatureId,
}

fn part() -> Part {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    block_on(&mut s, xy, v(0.0, 0.0), v(60.0, 40.0), 30.0);
    let boss = block_on(&mut s, xy, v(15.0, 15.0), v(25.0, 25.0), 30.0);
    block_on(&mut s, xy, v(50.0, 10.0), v(70.0, 30.0), 10.0);
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.set_field(
        "f_pl_type",
        FieldValue::Choice {
            options: REF_PLANE_TYPES,
            selected: 0,
        },
    );
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    let plane = last(&s);
    // The boss is inside the base, as high as it, so it adds nothing yet and says so.
    assert_eq!(s.cx.build.errors, [(boss, "warn_adds_nothing")]);
    assert!(close(volume(&s), BASE + LUG), "{}", volume(&s));
    assert!(close(top(&s), 30.0));
    Part {
        boss_sketch: id_of(&s, "Sketch.2"),
        boss,
        plane,
        s,
    }
}

/// What the Reference box is given: a plane feature or a face.
#[derive(Clone, Copy)]
enum Target {
    Plane(FeatureId),
    Face(FeatureId, SubRef),
}

/// Opens Change Sketch Support from the sketch, as the tree's contextual
/// menu does (the sketch selected), and picks `reference`.
fn change(s: &mut Session, sketch: FeatureId, reference: Target) {
    s.click_empty();
    s.click(sketch, false);
    assert!(s.enabled(RUN));
    assert!(s.run(RUN));
    assert_eq!(s.active_id(), Some(RUN));
    match reference {
        Target::Plane(id) => s.click(id, false),
        Target::Face(feature, sub) => s.click_sub(feature, sub, false),
    }
}

fn sub(s: &Session, z: f64) -> Target {
    let (feature, sub) = up_face_at(s, z);
    Target::Face(feature, sub)
}

/// The value of dialog row `key`.
fn field(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

#[test]
fn a_boss_sketch_moves_to_an_offset_plane_and_to_a_face_and_back() {
    let Part {
        mut s,
        boss_sketch,
        boss,
        plane,
    } = part();
    let elements = s.cx.doc.sketch(boss_sketch).unwrap().elements.clone();
    let constraints = s.cx.doc.sketch(boss_sketch).unwrap().constraints.clone();

    // To Plane.1 (z = 20): the boss now stands 20 above the base.
    change(&mut s, boss_sketch, Target::Plane(plane));
    assert_eq!(
        field(&s, "f_css_sketch"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(boss_sketch)),
            active: false
        }),
        "the selected sketch fills the Sketch box"
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let sk = s.cx.doc.sketch(boss_sketch).unwrap();
    assert_eq!(sk.support, Support::Plane(plane));
    assert_eq!(
        sk.elements, elements,
        "the geometry stays in sketch coordinates"
    );
    assert_eq!(sk.constraints, constraints);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(
        close(volume(&s), BASE + LUG + 20.0 * BOSS),
        "{}",
        volume(&s)
    );
    assert!(close(top(&s), 50.0), "{}", top(&s));
    let frame = s.cx.sketch_plane(boss_sketch).unwrap();
    assert!(close(frame.origin.z, 20.0));
    assert!(s.cx.build.shape(boss).is_some());

    // To the top face of the base (Pad.1, z = 30).
    let face = sub(&s, 30.0);
    change(&mut s, boss_sketch, face);
    s.ok();
    assert_eq!(s.error, None);
    assert!(matches!(
        s.cx.doc.sketch(boss_sketch).unwrap().support,
        Support::Face(f) if f.feature == id_of(&s, "Pad.1")
    ));
    assert!(
        close(volume(&s), BASE + LUG + 30.0 * BOSS),
        "{}",
        volume(&s)
    );
    assert!(close(top(&s), 60.0), "{}", top(&s));
    // The boss stays over (15..25, 15..25): absolute coordinates.
    let frame = s.cx.sketch_plane(boss_sketch).unwrap();
    assert!(frame
        .origin
        .abs_diff_eq(glam::DVec3::new(0.0, 0.0, 30.0), 1e-9));
    assert!(frame.x.abs_diff_eq(glam::DVec3::X, 1e-9));

    // The face support follows the face: a longer base lifts the boss.
    let base = id_of(&s, "Pad.1");
    s.activate(base);
    s.set_field("f_length", FieldValue::Length(35.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(top(&s), 65.0), "{}", top(&s));
    assert!(s.run("undo"));

    // Back to the xy plane: the part as it was.
    let xy = id_of(&s, "xy plane");
    change(&mut s, boss_sketch, Target::Plane(xy));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BASE + LUG), "{}", volume(&s));
    assert!(close(top(&s), 30.0));
}

#[test]
fn undo_redo_save_and_open_keep_the_new_support() {
    let Part {
        mut s,
        boss_sketch,
        plane,
        ..
    } = part();
    let depth = s.cx.doc.undo_depth();
    change(&mut s, boss_sketch, Target::Plane(plane));
    s.ok();
    assert_eq!(s.cx.doc.undo_depth(), depth + 1, "one undo step");
    let moved = volume(&s);
    assert!(s.run("undo"));
    assert!(matches!(
        s.cx.doc.sketch(boss_sketch).unwrap().support,
        Support::Plane(id) if id == id_of(&s, "xy plane")
    ));
    assert!(close(volume(&s), BASE + LUG));
    assert!(s.run("redo"));
    assert_eq!(
        s.cx.doc.sketch(boss_sketch).unwrap().support,
        Support::Plane(plane)
    );
    assert!(close(volume(&s), moved));
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(
        t.cx.doc.sketch(boss_sketch).unwrap().support,
        Support::Plane(plane)
    );
    assert!(close(volume(&t), moved));
    assert!(close(top(&t), 50.0));
    // The same support again changes nothing and adds no undo step.
    let depth = s.cx.doc.undo_depth();
    change(&mut s, boss_sketch, Target::Plane(plane));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), depth);
}

#[test]
fn a_support_built_from_the_sketch_or_after_it_is_refused() {
    let Part {
        mut s,
        boss_sketch,
        plane,
        ..
    } = part();
    // Move the boss up first so its own end face stands out (z = 50).
    change(&mut s, boss_sketch, Target::Plane(plane));
    s.ok();
    let before = s.cx.doc.to_json_at(None);
    // The boss's own end face: a cycle.
    let own = sub(&s, 50.0);
    change(&mut s, boss_sketch, own);
    let note = s.field_text("f_css_state");
    assert!(note.contains("cycle") && note.contains("Pad.2"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_css_cycle"));
    assert_eq!(s.active_id(), Some(RUN), "the dialog stays open");
    s.cancel();
    // The lug's top face: Pad.3 comes after the sketch in PartBody.
    let lug = sub(&s, 10.0);
    change(&mut s, boss_sketch, lug);
    let note = s.field_text("f_css_state");
    assert!(
        note.contains("after the sketch") && note.contains("Pad.3"),
        "{note}"
    );
    s.ok();
    assert_eq!(s.error, Some("err_css_after"));
    s.cancel();
    assert_eq!(s.cx.doc.to_json_at(None), before, "nothing changed");
    // A pad selected: the command is greyed out (the pad's tree menu).
    s.click_empty();
    s.click(id_of(&s, "Pad.1"), false);
    assert!(!s.enabled(RUN));
}

#[test]
fn an_empty_dialog_says_what_is_missing_on_ok_only() {
    let Part {
        mut s,
        boss_sketch,
        plane,
        ..
    } = part();
    s.click_empty();
    assert!(s.enabled(RUN), "tool search opens it with nothing selected");
    assert!(s.run(RUN));
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_css_state"), "");
    assert_eq!(
        field(&s, "f_css_sketch"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    s.ok();
    assert_eq!(s.error, Some("err_css_no_sketch"));
    assert_eq!(s.active_id(), Some(RUN));
    // A click on the sketch in the tree fills the Sketch box, then the
    // Reference box is active.
    s.click(boss_sketch, false);
    s.ok();
    assert_eq!(s.error, Some("err_css_no_reference"));
    s.click(plane, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    assert_eq!(
        s.cx.doc.sketch(boss_sketch).unwrap().support,
        Support::Plane(plane)
    );
}

#[test]
fn another_positioning_alone_keeps_the_support() {
    let Part {
        mut s, boss_sketch, ..
    } = part();
    let support = s.cx.doc.sketch(boss_sketch).unwrap().support;
    s.click_empty();
    s.click(boss_sketch, false);
    assert!(s.run(RUN));
    s.set_field(
        "f_pos_type",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.set_field("f_pos_reverse_h", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let sketch = s.cx.doc.sketch(boss_sketch).unwrap();
    assert_eq!(sketch.support, support);
    assert!(sketch.positioning.as_ref().is_some_and(|p| p.reverse_h));
}
