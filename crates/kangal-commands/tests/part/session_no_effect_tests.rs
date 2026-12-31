// SPDX-License-Identifier: AGPL-3.0-or-later
//! A feature that changes nothing is made and says so: in its dialog, in the
//! tree, in the status line (docs/design/features.md, "A feature that
//! changes nothing"). One that does change the part, in whatever way, says
//! nothing.

use crate::command::{FieldValue, SelItem};
use crate::common::plates::{id_of, v};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;

type Corners = [(f64, f64); 2];

fn mm(v: f64) -> FieldValue {
    FieldValue::Length(v)
}

fn count(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

fn boxed(s: &mut Session, [(x0, y0), (x1, y1)]: Corners) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    for i in 0..4 {
        let line = SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        };
        s.cx.doc.sketch_mut(sketch).unwrap().add(line);
    }
    assert!(s.run("exit_sketch"));
    sketch
}

/// The dialog `command` on a rectangle of the xy plane, `length` high.
fn extrude(s: &mut Session, command: &str, corners: Corners, length: f64) {
    boxed(s, corners);
    assert!(s.run(command));
    s.set_field("f_length", mm(length));
    if command == "pocket" {
        s.set_field("f_reversed", FieldValue::Bool(true));
    }
}

fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A plate from the origin, 10 thick.
fn plate(w: f64, h: f64) -> Session {
    let mut s = Session::new();
    extrude(&mut s, "pad", [(0.0, 0.0), (w, h)], 10.0);
    ok(&mut s);
    s
}

/// The warning of `made` is `key`; the tree and the status line say it.
fn told(s: &Session, made: FeatureId, key: &str) {
    assert_eq!(s.cx.build.error(made), Some(key));
    assert!(!s.cx.build.any_failed());
    assert_eq!(s.warned_features(), [made]);
    let why = s.tree_warning(made).unwrap();
    let name = &s.cx.doc.feature(made).unwrap().name;
    assert_eq!(s.status_text, Some(format!("{name}: {why}")));
}

fn quiet(s: &Session, what: &str) {
    assert_eq!(s.warned_features(), [], "{what}: {:?}", s.status_text);
    assert_eq!(s.status_text, None, "{what}");
}

#[test]
fn a_pocket_beside_the_part_says_that_it_changes_nothing() {
    let mut s = plate(40.0, 20.0);
    extrude(&mut s, "pocket", [(60.0, 5.0), (70.0, 15.0)], 10.0);
    let note = s.field_text("f_extrude_state");
    assert!(note.starts_with("Changes nothing"), "{note}");
    let pocket = ok(&mut s);
    told(&s, pocket, "warn_removes_nothing");
    // Opened again it says the same; moved into the part, nothing.
    s.activate(pocket);
    assert_eq!(s.field_text("f_extrude_state"), note);
    s.ok();
    told(&s, pocket, "warn_removes_nothing");
    let pad = id_of(&s, "Pad.1");
    s.activate(pad);
    s.set_field("f_length", mm(12.0));
    s.ok();
    assert_eq!(s.warned_features(), [pocket], "still beside it");
}

#[test]
fn a_pocket_that_falls_beside_the_part_later_is_told_then() {
    let mut s = plate(40.0, 20.0);
    extrude(&mut s, "pocket", [(30.0, 5.0), (35.0, 15.0)], 10.0);
    let pocket = ok(&mut s);
    quiet(&s, "a pocket in the part");
    // The part is cut short: the pocket has nothing left to cut.
    let sketch = id_of(&s, "Sketch.1");
    s.cx.doc.checkpoint();
    for e in &mut s.cx.doc.sketch_mut(sketch).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            (a.x, b.x) = (a.x.min(25.0), b.x.min(25.0));
        }
    }
    s.refresh();
    told(&s, pocket, "warn_removes_nothing");
}

#[test]
fn a_pad_inside_the_part_says_that_it_changes_nothing() {
    let mut s = plate(40.0, 20.0);
    extrude(&mut s, "pad", [(5.0, 5.0), (15.0, 15.0)], 10.0);
    let pad = ok(&mut s);
    told(&s, pad, "warn_adds_nothing");
}

#[test]
fn a_body_that_lies_in_the_other_says_so() {
    for (command, corners, key) in [
        (
            "boolean_add",
            [(5.0, 5.0), (15.0, 15.0)],
            "warn_adds_nothing",
        ),
        (
            "boolean_remove",
            [(50.0, 5.0), (55.0, 15.0)],
            "warn_removes_nothing",
        ),
        (
            "boolean_intersect",
            [(-5.0, -5.0), (55.0, 25.0)],
            "warn_intersects_nothing",
        ),
    ] {
        let mut s = plate(40.0, 20.0);
        assert!(s.run("insert_body"));
        let body = id_of(&s, "Body.2");
        extrude(&mut s, "pad", corners, 10.0);
        ok(&mut s);
        s.click(body, false);
        assert!(s.run(command));
        let note = s.field_text("f_bool_state");
        assert!(note.starts_with("Changes nothing"), "{command}: {note}");
        let made = ok(&mut s);
        told(&s, made, key);
    }
}

/// Every way a feature can change a part without a face of its own.
#[test]
fn features_that_change_the_part_say_nothing() {
    // A plug flush in its pocket: only faces go.
    let mut s = plate(40.0, 20.0);
    let hole = [(10.0, 5.0), (20.0, 15.0)];
    extrude(&mut s, "pocket", hole, 10.0);
    ok(&mut s);
    extrude(&mut s, "pad", hole, 10.0);
    ok(&mut s);
    quiet(&s, "a plug");
    // The end cut off, the part made longer, a boss.
    for (command, corners) in [
        ("pocket", [(30.0, -5.0), (50.0, 25.0)]),
        ("pad", [(30.0, 0.0), (60.0, 20.0)]),
        ("pad", [(-10.0, 5.0), (0.0, 15.0)]),
    ] {
        extrude(&mut s, command, corners, 10.0);
        ok(&mut s);
        quiet(&s, command);
    }
    // A lump taken away whole.
    let mut s = plate(40.0, 20.0);
    extrude(&mut s, "pad", [(60.0, 0.0), (70.0, 20.0)], 10.0);
    ok(&mut s);
    extrude(&mut s, "pocket", [(55.0, -5.0), (75.0, 25.0)], 10.0);
    ok(&mut s);
    quiet(&s, "a lump");
}

#[test]
fn a_pocket_of_several_profiles_tells_how_many_miss() {
    let mut s = plate(40.0, 20.0);
    let sketch = boxed(&mut s, [(5.0, 5.0), (15.0, 15.0)]);
    for x in [30.0, 60.0, 80.0] {
        let circle = SketchEntity::Circle {
            center: v(x, 10.0),
            radius: 3.0,
        };
        s.cx.doc.sketch_mut(sketch).unwrap().add(circle);
    }
    s.refresh();
    s.click_empty();
    s.click(sketch, false);
    assert!(s.run("pocket"));
    s.set_field("f_length", mm(10.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    let pocket = ok(&mut s);
    told(&s, pocket, "warn_removes_partly");
    assert!(s.tree_warning(pocket).unwrap().contains("(2 of 4)"));
}

/// Up to last has nothing to end on there: refused, in words of a hole.
#[test]
fn a_hole_beside_the_part_says_where_there_is_no_material() {
    let mut s = plate(40.0, 20.0);
    s.click_empty();
    assert!(s.run("hole"));
    let (body, top) = crate::parts::face_at(&s, glam::DVec3::new(20.0, 10.0, 10.0));
    s.click_sub_at(body, top, glam::DVec3::new(60.0, 10.0, 10.0), false);
    let note = s.field_text("f_hole_state");
    assert!(note.starts_with("Changes nothing"), "blind: {note}");
    crate::parts::choose(&mut s, "f_hole_extension", "lt_up_to_last");
    s.ok();
    assert_eq!(s.error, Some("err_hole_misses"));
}

/// The dialog of a pattern of the selected feature, `n` by `m` by 10 mm.
fn pattern(s: &mut Session, n: i64, m: i64) {
    assert!(s.run("rect_pattern"));
    let (yz, zx) = (id_of(s, "yz plane"), id_of(s, "zx plane"));
    s.click(yz, false);
    s.set_field("f_pat_instances1", count(n));
    s.set_field("f_pat_spacing1", mm(10.0));
    s.set_field("f_pat_instances2", count(m));
    s.set_field("f_pat_spacing2", mm(10.0));
    let filled = Some(crate::command::Pick::Feature(zx));
    let slot = FieldValue::Slot {
        filled,
        active: true,
    };
    s.set_field("f_pat_reference2", slot);
    s.click(zx, false);
}

#[test]
fn a_pattern_tells_how_many_of_its_copies_miss_the_part() {
    for batching in [true, false] {
        crate::pattern::set_batching(batching);
        // One row of ten lies on the plate, nine rows beside it.
        let mut s = plate(100.0, 10.0);
        extrude(&mut s, "pocket", [(2.0, 2.0), (8.0, 8.0)], 10.0);
        ok(&mut s);
        pattern(&mut s, 10, 10);
        let note = s.field_text("f_pattern_state");
        assert!(note.contains("(90 of 99)"), "{note}");
        let made = ok(&mut s);
        told(&s, made, "warn_copies_some_nothing");
        // All of them on the part.
        s.activate(made);
        s.set_field("f_pat_instances2", count(1));
        s.ok();
        quiet(&s, "ten in a row");
        // None of them.
        s.activate(made);
        s.set_field("f_pat_spacing1", mm(200.0));
        s.ok();
        told(&s, made, "warn_copies_nothing");
    }
    crate::pattern::set_batching(true);
}

/// Copies that reach into each other and are one body before they meet the
/// part share its faces: which of them did nothing is not known then, and
/// none is blamed. One after the other they are counted.
#[test]
fn copies_that_overlap_are_counted_when_they_come_one_by_one() {
    for batching in [true, false] {
        crate::pattern::set_batching(batching);
        let mut s = plate(35.0, 20.0);
        // 15 wide and 10 apart, the plate ends at 35: the copies at 10 and
        // 20 lie in it, those from 30 on stand out.
        extrude(&mut s, "pad", [(0.0, 5.0), (15.0, 15.0)], 10.0);
        ok(&mut s);
        pattern(&mut s, 6, 1);
        let made = ok(&mut s);
        if batching {
            assert_eq!(s.cx.build.error(made), None);
            continue;
        }
        assert_eq!(s.cx.build.error(made), Some("warn_copies_some_nothing"));
        let why = s.tree_warning(made).unwrap();
        assert!(why.contains("(2 of 5)"), "{batching}: {why}");
    }
    crate::pattern::set_batching(true);
}

/// The line where a cylinder closes looks like an edge and is none.
#[test]
fn the_seam_of_a_cylinder_is_left_out_of_a_fillet_with_a_word() {
    let mut s = Session::new();
    crate::parts::sketch_on(&mut s, "xy plane");
    crate::parts::circle(&mut s, glam::DVec2::ZERO, 10.0);
    let sketch = crate::parts::exit(&mut s);
    crate::parts::pad(&mut s, sketch, 20.0);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    let shape = &s.cx.build.shapes[0];
    let (body, edges) = (shape.feature, shape.solid.edges.clone());
    // The rims first, the seam last: what was taken stays.
    for seam in [false, true] {
        for (i, e) in edges.iter().enumerate() {
            if e.seam == seam {
                s.click_sub(body, crate::naming::SubRef::Edge(i), true);
            }
        }
    }
    let note = s.field_text("f_fillet_state");
    assert!(note.contains("no edge of the part"), "{note}");
    s.ok();
    assert_eq!(s.error, None);
    let made = crate::parts::last(&s);
    match &s.cx.doc.feature(made).unwrap().kind {
        crate::doc::FeatureKind::EdgeFillet(f) => assert_eq!(f.objects.len(), 2),
        k => panic!("{k:?}"),
    }
}
