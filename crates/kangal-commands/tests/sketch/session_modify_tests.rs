// SPDX-License-Identifier: AGPL-3.0-or-later
//! Modify toolbar behaviour: Corner, Chamfer, Trim, Quick Trim, Break, Mirror,
//! Symmetry, Translate, Rotate, Scale and Offset, driven like a user.

use crate::command::FieldValue;
use crate::doc::{Document, FeatureId};
use crate::session::Session;
use crate::sketch::{ConstraintKind, Element, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_kernel::profile::arc_sweep;
use kangal_solve::Status;
use std::f64::consts::PI;

pub(crate) fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub(crate) fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "xy plane")
            .unwrap()
            .id;
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

pub(crate) fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

pub(crate) fn elements(s: &Session) -> Vec<Element> {
    sketch(s).elements.clone()
}

pub(crate) fn ids(s: &Session) -> Vec<ElementId> {
    elements(s).iter().map(|e| e.id).collect()
}

pub(crate) fn curve(s: &Session, id: ElementId) -> SketchEntity {
    sketch(s).element(id).unwrap().curve.clone()
}

pub(crate) fn kinds(s: &Session) -> Vec<ConstraintKind> {
    sketch(s)
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .collect()
}

pub(crate) fn count(s: &Session, f: impl Fn(&ConstraintKind) -> bool) -> usize {
    kinds(s).iter().filter(|k| f(k)).count()
}

pub(crate) fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-6
}

pub(crate) fn line(s: &Session, id: ElementId) -> (DVec2, DVec2) {
    match curve(s, id) {
        SketchEntity::Line { a, b } => (a, b),
        other => panic!("not a line: {other:?}"),
    }
}

/// (centre, start, end, radius, sweep) of an arc element.
pub(crate) fn arc(s: &Session, id: ElementId) -> (DVec2, DVec2, DVec2, f64, f64) {
    match curve(s, id) {
        SketchEntity::Arc { center, start, end } => (
            center,
            start,
            end,
            start.distance(center),
            arc_sweep(center, start, end),
        ),
        other => panic!("not an arc: {other:?}"),
    }
}

pub(crate) fn lock(s: &mut Session, key: &str, value: FieldValue) {
    s.set_live(key, Some(value));
}

pub(crate) fn solved(s: &Session) -> (Status, usize) {
    let solved = s.sketch_solved.as_ref().unwrap();
    (solved.status, solved.dof)
}

/// A rectangle from the origin with typed width and height: fully constrained.
/// Returns its four sides: bottom, right, top, left.
pub(crate) fn rectangle(s: &mut Session, w: f64, h: f64) -> Vec<ElementId> {
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    lock(s, "lf_width", FieldValue::Length(w));
    lock(s, "lf_height", FieldValue::Length(h));
    assert_eq!(s.active_id(), None);
    let ids = ids(s);
    assert_eq!(ids.len(), 4);
    ids
}

/// No constraint refers to an element that is not there, and the file written
/// from the document reads back the same.
pub(crate) fn assert_consistent(s: &Session) {
    let sk = sketch(s);
    for c in &sk.constraints {
        for r in c.kind.refs() {
            if let Some(id) = r.element() {
                assert!(
                    sk.element(id).is_some(),
                    "constraint {:?} refers to the missing element {id:?}",
                    c.kind
                );
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    for c in &sk.constraints {
        assert!(seen.insert(c.id), "duplicate constraint id {:?}", c.id);
    }
    // The file written from the document reads back with the same elements and
    // constraints (the text itself may differ in the last digit of a float).
    let text = s.cx.doc.to_json();
    let back = Document::from_json(&text).expect("the file reads back");
    let id = s.cx.active_sketch.unwrap();
    let (a, b) = (s.cx.doc.sketch(id).unwrap(), back.sketch(id).unwrap());
    assert_eq!(a.elements.len(), b.elements.len());
    assert_eq!(
        a.constraints.iter().map(|c| c.id).collect::<Vec<_>>(),
        b.constraints.iter().map(|c| c.id).collect::<Vec<_>>()
    );
    assert_eq!(a.next_element, b.next_element);
    assert_eq!(a.next_constraint, b.next_constraint);
}

/// Leaves the sketch and pads it; returns the pad's id.
pub(crate) fn pad(s: &mut Session, length: f64) -> FeatureId {
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let shape = s.cx.build.shape(pad).expect("a solid");
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    pad
}

pub(crate) fn volume(s: &Session, pad: FeatureId) -> f64 {
    s.cx.build.shape(pad).unwrap().mesh.volume()
}

fn value(s: &Session, key: &str) -> FieldValue {
    s.live_fields()
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no live field {key}"))
        .value
}

// ---- Corner -----------------------------------------------------------------------

#[test]
fn a_new_rectangle_is_fully_constrained() {
    let mut s = sketcher();
    rectangle(&mut s, 40.0, 20.0);
    assert_eq!(solved(&s), (Status::Iso, 0));
}

#[test]
fn a_typed_radius_rounds_a_rectangle_corner_and_it_stays_fully_constrained() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    let undo_depth = s.cx.doc.can_undo();
    assert!(undo_depth);
    assert!(s.run("corner"));
    assert_eq!(s.active_id(), Some("corner"));
    assert_eq!(
        s.prompt(),
        "Select the first element, or the point where two elements meet"
    );
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    assert_eq!(s.prompt(), "Click to round this corner, or type the radius");
    assert!(s.request().point && s.request().pick.is_none());
    lock(&mut s, "lf_radius", FieldValue::Length(5.0));
    assert_eq!(s.active_id(), None, "one corner fits: typing finishes it");
    assert_eq!(s.error, None);

    // Both sides are cut back to the tangent points, the arc joins them.
    assert_eq!(ids(&s).len(), 5);
    assert!(near(line(&s, r[0]).0, v(0.0, 0.0)));
    assert!(near(line(&s, r[0]).1, v(35.0, 0.0)));
    assert!(near(line(&s, r[1]).0, v(40.0, 5.0)));
    assert!(near(line(&s, r[1]).1, v(40.0, 20.0)));
    let joint = *ids(&s).last().unwrap();
    let (c, _, _, radius, sweep) = arc(&s, joint);
    assert!(near(c, v(35.0, 5.0)));
    assert!((radius - 5.0).abs() < 1e-6);
    assert!((sweep - PI / 2.0).abs() < 1e-6);

    // The old corner's coincidence is gone, the joints and tangencies are in.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        // origin + three other corners + two joints
        1 + 3 + 2
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        2
    );
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Radius { value, .. } if (*value - 5.0).abs() < 1e-9)
        ),
        1
    );
    // Horizontal / vertical of the sides stay, and so do their dimensions (at
    // the new, shorter lengths): the sketch is still fully defined.
    assert_eq!(
        count(&s, |k| matches!(
            k,
            ConstraintKind::Horizontal { .. } | ConstraintKind::Vertical { .. }
        )),
        4
    );
    let lengths: Vec<f64> = kinds(&s)
        .iter()
        .filter_map(|k| match k {
            ConstraintKind::Length { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    assert_eq!(lengths.len(), 2);
    assert!(lengths.iter().any(|l| (l - 35.0).abs() < 1e-9));
    assert!(lengths.iter().any(|l| (l - 15.0).abs() < 1e-9));
    assert_eq!(solved(&s), (Status::Iso, 0));
    assert!(s.cx.selection.is_empty());
    assert_consistent(&s);

    // One undo step brings the square corner back.
    assert!(s.run("undo"));
    assert_eq!(ids(&s).len(), 4);
    assert!(near(line(&s, r[0]).1, v(40.0, 0.0)));
    assert_eq!(solved(&s), (Status::Iso, 0));
}

#[test]
fn the_pad_of_a_rounded_rectangle_follows_the_corner() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    s.run("corner");
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    lock(&mut s, "lf_radius", FieldValue::Length(5.0));
    let p = pad(&mut s, 10.0);
    let corner_cut = 5.0 * 5.0 * (1.0 - PI / 4.0);
    let expected = (40.0 * 20.0 - corner_cut) * 10.0;
    assert!(
        (volume(&s, p) - expected).abs() < expected * 5e-3,
        "{} vs {expected}",
        volume(&s, p)
    );
}

#[test]
fn a_corner_by_clicks_takes_its_radius_from_the_mouse() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    s.run("corner");
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    s.hover(v(36.0, 4.0), 0.0);
    let fields = s.live_fields();
    assert_eq!(fields.len(), 1);
    assert!(!fields[0].locked);
    assert!(
        matches!(fields[0].value, FieldValue::Length(r) if (r - 4.0).abs() < 1e-3),
        "{:?}",
        fields[0].value
    );
    assert_eq!(s.rubber().len(), 1, "the arc to be made is shown");
    s.point(v(36.0, 4.0), 0.0);
    assert_eq!(s.active_id(), None);
    let joint = *ids(&s).last().unwrap();
    let (c, _, _, radius, _) = arc(&s, joint);
    assert!((radius - 4.0).abs() < 1e-3);
    assert!(near(c, v(40.0 - radius, radius)));
    // No radius was typed: no dimension, so the corner can still move.
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Radius { .. })), 0);
    assert_eq!(solved(&s).0, Status::Under);
    assert_consistent(&s);
}

#[test]
fn a_corner_can_start_from_the_selection_or_the_point_where_the_lines_meet() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    // Selection first.
    s.click_element(r[1], false);
    s.click_element(r[2], true);
    assert!(s.run("corner"));
    assert_eq!(s.prompt(), "Click to round this corner, or type the radius");
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    assert_eq!(s.active_id(), None);
    assert_eq!(ids(&s).len(), 5);
    s.run("undo");
    // The corner point of the rectangle stands for both of its sides.
    assert!(s.run("corner"));
    s.click_point(Ref::end(r[0]), false);
    assert_eq!(s.prompt(), "Click to round this corner, or type the radius");
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    assert_eq!(ids(&s).len(), 5);
    assert!(near(line(&s, r[0]).1, v(37.0, 0.0)));
}

#[test]
fn corner_starts_with_nothing_selected_and_escape_leaves_the_sketch_alone() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    s.click_empty();
    assert!(s.run("corner"));
    assert_eq!(s.error, None);
    assert_eq!(s.notice, None);
    assert_eq!(s.active_id(), Some("corner"));
    assert!(s.live_fields().is_empty(), "nothing to size yet");
    s.click_element(r[0], false);
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert_eq!(ids(&s).len(), 4);
    assert!(near(line(&s, r[0]).1, v(40.0, 0.0)));
    // Clicking a point (the origin) does not pick an element or fail.
    assert!(s.run("corner"));
    s.click_point(Ref::ORIGIN, false);
    assert_eq!(s.active_id(), Some("corner"));
}

#[test]
fn crossing_lines_wait_for_the_click_that_chooses_the_corner() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(-20.0, 0.0), 0.0);
    s.point(v(20.0, 0.0), 0.0);
    s.run("line");
    s.point(v(0.0, -20.0), 0.0);
    s.point(v(0.0, 20.0), 0.0);
    let (a, b) = (ids(&s)[0], ids(&s)[1]);
    s.run("corner");
    s.click_element(a, false);
    s.click_element(b, false);
    lock(&mut s, "lf_radius", FieldValue::Length(4.0));
    assert_eq!(
        s.active_id(),
        Some("corner"),
        "four corners fit: the click chooses"
    );
    assert_eq!(s.rubber().len(), 1);
    s.hover(v(10.0, -10.0), 0.0);
    s.point(v(10.0, -10.0), 0.0);
    assert_eq!(s.active_id(), None);
    let joint = *ids(&s).last().unwrap();
    assert!(near(arc(&s, joint).0, v(4.0, -4.0)));
    // The half of each line on the other side of the corner is gone.
    assert!(near(line(&s, a).0, v(4.0, 0.0)) || near(line(&s, a).1, v(4.0, 0.0)));
    assert!(near(line(&s, b).0, v(0.0, -4.0)) || near(line(&s, b).1, v(0.0, -4.0)));
    assert_consistent(&s);
}

#[test]
fn a_line_and_an_arc_are_rounded_with_a_tangent_arc() {
    let mut s = sketcher();
    // A line arriving at (30, 0) from the left, and a quarter arc leaving it
    // upwards around (40, 0).
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 0.0), 0.0);
    s.run("arc");
    s.point(v(40.0, 0.0), 0.0);
    s.point(v(40.0, 10.0), 0.0);
    s.point(v(30.0, 0.0), 0.0);
    let (l, a) = (ids(&s)[0], ids(&s)[1]);
    let before = arc(&s, a);
    assert!(
        near(before.1, v(40.0, 10.0)) && near(before.2, v(30.0, 0.0)),
        "{before:?}"
    );
    s.run("corner");
    s.click_element(l, false);
    s.click_element(a, false);
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    assert_eq!(s.active_id(), Some("corner"), "{:?}", s.notice);
    s.point(v(27.0, 3.0), 0.0);
    assert_eq!(s.active_id(), None);
    // The fillet arc is new, and so is a construction point at the old corner:
    // the line's end was on the H axis (clicked there), which held the line
    // level; the point keeps that.
    assert_eq!(ids(&s).len(), 4);
    assert!(matches!(curve(&s, ids(&s)[2]), SketchEntity::Point { p } if near(p, v(30.0, 0.0))));
    let joint = *ids(&s).last().unwrap();
    let (c, _, _, radius, _) = arc(&s, joint);
    // Tangent to the line (centre one radius above it) and outside the old arc.
    assert!((radius - 3.0).abs() < 1e-6);
    assert!((c.y - 3.0).abs() < 1e-6);
    assert!((c.distance(v(40.0, 0.0)) - 13.0).abs() < 1e-6, "{c:?}");
    assert!(near(line(&s, l).1, v(c.x, 0.0)));
    let (_, old_start, old_end, old_radius, _) = arc(&s, a);
    assert!((old_radius - 10.0).abs() < 1e-6);
    assert!(near(old_start, v(40.0, 10.0)), "the far end is kept");
    assert!(
        (old_end - v(40.0, 0.0)).length() - 10.0 < 1e-6
            && near(
                old_end,
                v(40.0, 0.0) + (c - v(40.0, 0.0)).normalize() * 10.0
            )
    );
    assert_consistent(&s);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        2
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
}

// ---- Chamfer ----------------------------------------------------------------------

/// Sets the Chamfer mode row: 0 Angle and Hypotenuse, 1 First and Second
/// Length, 2 Angle and First Length.
fn chamfer_mode(s: &mut Session, selected: usize) {
    s.set_field(
        "sk_chamfer_mode",
        FieldValue::Choice {
            options: &crate::commands::corner::CHAMFER_MODES,
            selected,
        },
    );
}

fn live_keys(s: &Session) -> Vec<&'static str> {
    s.live_fields().iter().map(|f| f.key).collect()
}

#[test]
fn typed_lengths_bevel_a_rectangle_corner_and_it_stays_fully_constrained() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    assert!(s.run("chamfer"));
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    // The default mode: Angle and Hypotenuse.
    assert_eq!(live_keys(&s), ["lf_length", "lf_angle"]);
    chamfer_mode(&mut s, 1);
    assert_eq!(live_keys(&s), ["lf_length1", "lf_length2"]);
    lock(&mut s, "lf_length1", FieldValue::Length(6.0));
    assert_eq!(s.active_id(), Some("chamfer"), "one length is not enough");
    lock(&mut s, "lf_length2", FieldValue::Length(4.0));
    assert_eq!(s.active_id(), None);
    // The four sides, the bevel and the construction point at the corner.
    assert_eq!(ids(&s).len(), 6);
    assert!(near(line(&s, r[0]).1, v(34.0, 0.0)));
    assert!(near(line(&s, r[1]).0, v(40.0, 4.0)));
    let bevel = *ids(&s).last().unwrap();
    let (a, b) = line(&s, bevel);
    assert!(near(a, v(34.0, 0.0)) && near(b, v(40.0, 4.0)));
    // What was typed is what is stored: 6 and 4 from the corner, not a
    // length of 7.21 and an angle.
    let mut along: Vec<f64> = kinds(&s)
        .iter()
        .filter_map(|k| match k {
            ConstraintKind::Distance { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    along.sort_by(f64::total_cmp);
    assert_eq!(along.len(), 2);
    assert!((along[0] - 4.0).abs() < 1e-9 && (along[1] - 6.0).abs() < 1e-9);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Length { .. })), 2);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Angle { .. })), 0);
    assert_eq!(solved(&s), (Status::Iso, 0));
    assert_consistent(&s);
    let p = pad(&mut s, 5.0);
    let expected = (40.0 * 20.0 - 6.0 * 4.0 / 2.0) * 5.0;
    assert!((volume(&s, p) - expected).abs() < 1e-6 * expected);
}

#[test]
fn a_length_and_an_angle_make_a_chamfer_and_the_mouse_makes_one_without_dimensions() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    s.run("chamfer");
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    chamfer_mode(&mut s, 2);
    lock(&mut s, "lf_length1", FieldValue::Length(5.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(PI / 4.0));
    assert_eq!(s.active_id(), None);
    let bevel = *ids(&s).last().unwrap();
    let (a, b) = line(&s, bevel);
    assert!(
        near(a, v(35.0, 0.0)) && near(b, v(40.0, 5.0)),
        "{a:?} {b:?}"
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Distance { .. })),
        1
    );
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Angle { .. })), 1);
    assert_eq!(solved(&s), (Status::Iso, 0));
    s.run("undo");
    // By the mouse alone: no dimensions are added.
    s.run("chamfer");
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    s.hover(v(37.0, 3.0), 0.0);
    // The mode used last comes back.
    assert_eq!(live_keys(&s), ["lf_length1", "lf_angle"]);
    assert!(matches!(value(&s, "lf_length1"), FieldValue::Length(l) if (l - 3.0).abs() < 1e-6));
    s.point(v(37.0, 3.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Angle { .. })), 0);
    assert_eq!(solved(&s).0, Status::Under);
    assert_consistent(&s);
}

#[test]
fn a_typed_chamfer_angle_is_positive_at_every_corner_and_in_either_pick_order() {
    // The angle dimension read "-45 deg" on some corners. A rectangle
    // (counter-clockwise) and a profile drawn clockwise.
    for (clockwise, reversed) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut s = sketcher();
        let r = if clockwise {
            assert!(s.run("profile"));
            for p in [
                (5.0, 5.0),
                (5.0, 25.0),
                (45.0, 25.0),
                (45.0, 5.0),
                (5.0, 5.0),
            ] {
                s.point(v(p.0, p.1), 0.0);
            }
            assert_eq!(s.active_id(), None);
            ids(&s)
        } else {
            rectangle(&mut s, 40.0, 20.0)
        };
        for i in 0..4 {
            let (a, b) = (r[i], r[(i + 1) % 4]);
            let (a, b) = if reversed { (b, a) } else { (a, b) };
            assert!(s.run("chamfer"));
            s.click_element(a, false);
            s.click_element(b, false);
            lock(&mut s, "lf_length", FieldValue::Length(2f64.sqrt()));
            lock(&mut s, "lf_angle", FieldValue::Angle(PI / 4.0));
            assert_eq!(s.active_id(), None);
        }
        let angles: Vec<f64> = kinds(&s)
            .iter()
            .filter_map(|k| match k {
                ConstraintKind::Angle { value, .. } => Some(*value),
                _ => None,
            })
            .collect();
        assert_eq!(angles.len(), 4);
        for a in angles {
            assert!(a > 0.0, "clockwise {clockwise}, reversed {reversed}: {a}");
            let off = (a - PI / 4.0).abs().min((a - 3.0 * PI / 4.0).abs());
            assert!(
                off < 1e-9,
                "clockwise {clockwise}, reversed {reversed}: {a}"
            );
        }
        assert_ne!(solved(&s).0, Status::Over);
        assert_consistent(&s);
    }
}

/// The default mode, Angle and Hypotenuse, takes the chamfer's own length and
/// stores it with the angle.
#[test]
fn a_hypotenuse_and_an_angle_make_the_default_chamfer() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    assert!(s.run("chamfer"));
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    s.hover(v(38.0, 1.0), 0.0);
    lock(&mut s, "lf_length", FieldValue::Length(5.0 * 2f64.sqrt()));
    assert_eq!(s.active_id(), Some("chamfer"));
    // The length alone keeps the mouse's proportions.
    assert!(
        matches!(value(&s, "lf_length"), FieldValue::Length(l) if (l - 5.0 * 2f64.sqrt()).abs() < 1e-9)
    );
    lock(&mut s, "lf_angle", FieldValue::Angle(PI / 4.0));
    assert_eq!(s.active_id(), None);
    let (a, b) = line(&s, *ids(&s).last().unwrap());
    assert!(
        near(a, v(35.0, 0.0)) && near(b, v(40.0, 5.0)),
        "{a:?} {b:?}"
    );
    assert_eq!(ids(&s).len(), 5, "no corner point in this mode");
    let lengths: Vec<f64> = kinds(&s)
        .iter()
        .filter_map(|k| match k {
            ConstraintKind::Length { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    assert!(lengths.iter().any(|l| (l - 5.0 * 2f64.sqrt()).abs() < 1e-9));
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Angle { .. })), 1);
    assert_eq!(solved(&s), (Status::Iso, 0));
    assert_consistent(&s);
}

/// A mode switch keeps the picks and drops values the new mode does not
/// show.
#[test]
fn switching_the_chamfer_mode_keeps_the_picks() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    assert!(s.run("chamfer"));
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    lock(&mut s, "lf_angle", FieldValue::Angle(PI / 6.0));
    chamfer_mode(&mut s, 1);
    assert_eq!(s.active_id(), Some("chamfer"));
    assert!(s.live_fields().iter().all(|f| !f.locked));
    lock(&mut s, "lf_length1", FieldValue::Length(3.0));
    lock(&mut s, "lf_length2", FieldValue::Length(3.0));
    assert_eq!(s.active_id(), None);
    let (a, b) = line(&s, *ids(&s).last().unwrap());
    assert!(
        near(a, v(37.0, 0.0)) && near(b, v(40.0, 3.0)),
        "{a:?} {b:?}"
    );
}

#[test]
fn chamfer_ignores_circles_and_starts_empty() {
    let mut s = sketcher();
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 0.0), 0.0);
    let a = ids(&s)[0];
    assert!(s.run("chamfer"));
    s.click_element(a, false);
    assert_eq!(
        s.prompt(),
        "Select the first line, or the point where two lines meet"
    );
    assert_eq!(s.active_id(), Some("chamfer"));
}

#[test]
fn corner_repeats_while_sticky() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    assert!(s.run_sticky("corner"));
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    assert_eq!(s.active_id(), Some("corner"), "it starts again");
    assert_eq!(
        s.prompt(),
        "Select the first element, or the point where two elements meet"
    );
    s.click_element(r[1], false);
    s.click_element(r[2], false);
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    assert_eq!(ids(&s).len(), 6);
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.sticky(), None);
}

// ---- Trim, Quick Trim, Break -------------------------------------------------------

/// A line drawn by clicks (no snapping to anything else is wanted).
fn draw_line(s: &mut Session, a: (f64, f64), b: (f64, f64)) -> ElementId {
    assert!(s.run("line"));
    s.point(v(a.0, a.1), 0.0);
    s.point(v(b.0, b.1), 0.0);
    *ids(s).last().unwrap()
}

fn cross(s: &mut Session) -> (ElementId, ElementId) {
    let a = draw_line(s, (-10.0, 0.0), (10.0, 0.0));
    let b = draw_line(s, (0.0, -10.0), (0.0, 10.0));
    (a, b)
}

#[test]
fn quick_trim_removes_the_clicked_piece_up_to_the_crossings() {
    let mut s = sketcher();
    let (a, b) = cross(&mut s);
    assert!(s.run("quick_trim"));
    assert!(s.request().point);
    s.point(v(5.0, 0.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(line(&s, a), (v(-10.0, 0.0), v(0.0, 0.0)));
    assert_eq!(ids(&s).len(), 2);
    s.run("quick_trim");
    s.point(v(0.0, 5.0), 0.0);
    assert_eq!(line(&s, b), (v(0.0, -10.0), v(0.0, 0.0)));
    assert_consistent(&s);
    // One undo step per click.
    s.run("undo");
    assert_eq!(line(&s, b), (v(0.0, -10.0), v(0.0, 10.0)));
    assert_eq!(line(&s, a), (v(-10.0, 0.0), v(0.0, 0.0)));
}

#[test]
fn quick_trim_of_a_middle_piece_leaves_two_lines_that_keep_their_direction() {
    let mut s = sketcher();
    // Off the H axis: a line on it lies on the axis instead.
    let a = draw_line(&mut s, (0.0, 1.0), (10.0, 1.0));
    draw_line(&mut s, (3.0, -2.0), (3.0, 2.0));
    draw_line(&mut s, (7.0, -2.0), (7.0, 2.0));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        1
    );
    s.run("quick_trim");
    s.point(v(5.0, 1.0), 0.0);
    assert_eq!(ids(&s).len(), 4);
    assert_eq!(line(&s, a), (v(0.0, 1.0), v(3.0, 1.0)));
    let new = *ids(&s).last().unwrap();
    assert_eq!(line(&s, new), (v(7.0, 1.0), v(10.0, 1.0)));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        2,
        "both pieces stay horizontal"
    );
    assert_consistent(&s);
    assert_ne!(solved(&s).0, Status::Inconsistent);
}

#[test]
fn quick_trim_deletes_an_element_nothing_limits_and_ignores_empty_space() {
    let mut s = sketcher();
    let a = draw_line(&mut s, (0.0, 0.0), (10.0, 0.0));
    draw_line(&mut s, (0.0, 20.0), (10.0, 20.0));
    s.run("quick_trim");
    s.point(v(5.0, 10.0), 0.0);
    assert_eq!(s.active_id(), Some("quick_trim"), "nothing under the click");
    assert_eq!(ids(&s).len(), 2);
    s.point(v(5.0, 0.0), 0.0);
    assert!(!ids(&s).contains(&a));
    assert_eq!(ids(&s).len(), 1);
    s.run("undo");
    assert_eq!(ids(&s).len(), 2);
}

#[test]
fn a_circle_cut_twice_becomes_an_arc() {
    let mut s = sketcher();
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(5.0, 0.0), 0.0);
    let c = *ids(&s).last().unwrap();
    draw_line(&mut s, (3.0, -8.0), (3.0, 8.0));
    s.run("quick_trim");
    s.point(v(5.0, 0.0), 0.0);
    // The cap right of the line is gone: one long arc remains.
    let (centre, _, _, radius, sweep) = arc(&s, c);
    assert!(near(centre, v(0.0, 0.0)) && (radius - 5.0).abs() < 1e-9);
    let cap = 2.0 * (4.0f64).atan2(3.0);
    assert!((sweep - (2.0 * PI - cap)).abs() < 1e-9, "{sweep}");
    assert_eq!(ids(&s).len(), 2);
    assert_consistent(&s);
}

#[test]
fn trim_keeps_the_clicked_parts_and_joins_them() {
    let mut s = sketcher();
    let (a, b) = cross(&mut s);
    assert!(s.run("trim"));
    assert_eq!(s.prompt(), "Click the part of the first element to keep");
    s.point(v(-5.0, 0.0), 0.0);
    assert_eq!(s.active_id(), Some("trim"));
    assert_eq!(s.prompt(), "Click the part of the second element to keep");
    assert_eq!(s.cx.selection.len(), 1, "the first element is highlighted");
    s.point(v(0.0, -5.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(line(&s, a), (v(-10.0, 0.0), v(0.0, 0.0)));
    assert_eq!(line(&s, b), (v(0.0, -10.0), v(0.0, 0.0)));
    // The cross lies on the axes: the kept ends stay on them.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { a, b }
            if a.element().is_some() && b.element().is_some())),
        1,
        "the ends that meet are joined"
    );
    assert_consistent(&s);
    s.run("undo");
    assert_eq!(line(&s, a), (v(-10.0, 0.0), v(10.0, 0.0)));
    assert_eq!(line(&s, b), (v(0.0, -10.0), v(0.0, 10.0)));
}

#[test]
fn trim_extends_lines_that_stop_short_of_each_other() {
    let mut s = sketcher();
    let a = draw_line(&mut s, (0.0, 0.0), (10.0, 0.0));
    let b = draw_line(&mut s, (15.0, -5.0), (15.0, -1.0));
    s.run("trim");
    s.point(v(5.0, 0.0), 0.0);
    s.point(v(15.0, -3.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(line(&s, a), (v(0.0, 0.0), v(15.0, 0.0)));
    assert_eq!(line(&s, b), (v(15.0, -5.0), v(15.0, 0.0)));
    // (the line's own start sits on the origin)
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { a, b } if
            *a == Ref::end(ids(&s)[0]) && *b == Ref::end(ids(&s)[1]))),
        1,
        "{:?}",
        kinds(&s)
    );
    assert_consistent(&s);
}

#[test]
fn trim_beside_a_constrained_rectangle_leaves_the_rectangle_alone() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    // A line across the right side: trimmed to the side, it keeps the lower
    // part and the rectangle stays fully defined.
    let extra = draw_line(&mut s, (30.0, 25.0), (45.0, 10.0));
    s.run("trim");
    s.point(v(42.0, 13.0), 0.0);
    s.point(v(40.0, 5.0), 0.0);
    assert_eq!(s.active_id(), None);
    let (a, b) = line(&s, extra);
    assert!(
        near(a, v(40.0, 15.0)) || near(b, v(40.0, 15.0)),
        "{a:?} {b:?}"
    );
    assert!(near(line(&s, r[1]).0, v(40.0, 0.0)));
    assert!(near(line(&s, r[1]).1, v(40.0, 15.0)));
    assert_consistent(&s);
}

/// The curves of the sketch (not its points), in order.
fn curves(s: &Session) -> Vec<ElementId> {
    elements(s)
        .iter()
        .filter(|e| !matches!(e.curve, SketchEntity::Point { .. }))
        .map(|e| e.id)
        .collect()
}

/// The construction points of the sketch.
fn construction_points(s: &Session) -> Vec<ElementId> {
    elements(s)
        .iter()
        .filter(|e| {
            matches!(e.curve, SketchEntity::Point { .. })
                && e.role == crate::sketch::ElementRole::Construction
        })
        .map(|e| e.id)
        .collect()
}

#[test]
fn break_splits_an_element_at_a_point_or_where_another_element_crosses() {
    let mut s = sketcher();
    // Off the H axis: a line on it lies on the axis instead.
    let a = draw_line(&mut s, (0.0, 1.0), (10.0, 1.0));
    assert!(s.run("break"));
    assert_eq!(s.prompt(), "Click the element to break");
    s.point(v(2.0, 1.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Click the breaking point, or the element that limits it"
    );
    s.point(v(4.0, 4.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(curves(&s).len(), 2);
    assert_eq!(line(&s, a), (v(0.0, 1.0), v(4.0, 1.0)));
    let b = *curves(&s).last().unwrap();
    assert_eq!(line(&s, b), (v(4.0, 1.0), v(10.0, 1.0)));
    // A construction point is left at the break, both ends on it.
    let points = construction_points(&s);
    assert_eq!(points.len(), 1);
    assert_eq!(curve(&s, points[0]), SketchEntity::Point { p: v(4.0, 1.0) });
    for end in [Ref::end(a), Ref::start(b)] {
        assert_eq!(
            count(&s, |k| matches!(k, ConstraintKind::Coincident { a, b } if
                *a == end && *b == Ref::start(points[0]))),
            1
        );
    }
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        2
    );
    // The other way: where a second element crosses it.
    let c = draw_line(&mut s, (7.0, -3.0), (7.0, 3.0));
    s.run("break");
    s.point(v(9.0, 1.0), 0.0);
    s.point(v(7.0, 2.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(curves(&s).len(), 4);
    assert_eq!(construction_points(&s).len(), 2);
    assert!(curves(&s).contains(&c));
    assert_eq!(line(&s, b), (v(4.0, 1.0), v(7.0, 1.0)));
    assert_consistent(&s);
    s.run("undo");
    assert_eq!(curves(&s).len(), 3);
    assert_eq!(construction_points(&s).len(), 1);
}

#[test]
fn a_circle_is_broken_into_two_arcs_by_a_line_through_it() {
    let mut s = sketcher();
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(5.0, 0.0), 0.0);
    let c = *ids(&s).last().unwrap();
    draw_line(&mut s, (-8.0, 0.0), (8.0, 0.0));
    s.run("break");
    s.point(v(0.0, 5.0), 0.0);
    s.point(v(-8.0, 0.0), 0.0);
    assert_eq!(curves(&s).len(), 3, "{:?}", s.notice);
    let (centre, _, _, radius, sweep) = arc(&s, c);
    assert!(near(centre, v(0.0, 0.0)) && (radius - 5.0).abs() < 1e-9);
    assert!((sweep - PI).abs() < 1e-9);
    // Both joints, each through its construction point.
    let points = construction_points(&s);
    assert_eq!(points.len(), 2, "both joints");
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { b, .. } if
            points.iter().any(|p| *b == Ref::start(*p)))),
        4
    );
    // The centre on the origin follows both arcs.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { a, b } if
            matches!(a.part, crate::sketch::Part::Center) && *b == Ref::ORIGIN)),
        2
    );
    assert_consistent(&s);
}

#[test]
fn the_trim_tools_start_with_nothing_selected_and_escape_cleanly() {
    for id in ["trim", "quick_trim", "break"] {
        let mut s = sketcher();
        cross(&mut s);
        s.click_empty();
        assert!(s.run(id), "{id}");
        assert_eq!(s.error, None);
        assert_eq!(s.notice, None);
        assert_eq!(s.active_id(), Some(id));
        s.point(v(100.0, 100.0), 0.0);
        assert_eq!(s.active_id(), Some(id), "a click on nothing is ignored");
        s.cancel();
        assert_eq!(s.active_id(), None);
        assert_eq!(ids(&s).len(), 2);
    }
    // Quick Trim repeats while sticky.
    let mut s = sketcher();
    let (a, _) = cross(&mut s);
    assert!(s.run_sticky("quick_trim"));
    s.point(v(5.0, 0.0), 0.0);
    assert_eq!(s.active_id(), Some("quick_trim"));
    s.point(v(-5.0, 0.0), 0.0);
    assert_eq!(s.active_id(), Some("quick_trim"));
    assert!(!ids(&s).contains(&a), "nothing limits what is left of it");
    s.cancel();
}

// ---- Mirror, Symmetry, Translate, Rotate, Scale, Offset -----------------------------

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .unwrap_or_else(|| panic!("no dialog"))
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

fn redundant(s: &Session) -> usize {
    let solved = s.sketch_solved.as_ref().unwrap();
    solved.redundant.len() + solved.conflicting.len()
}

#[test]
fn every_modify_dialog_opens_empty_refuses_ok_and_cancels_cleanly() {
    for id in [
        "mirror",
        "symmetry",
        "translate",
        "rotate",
        "scale",
        "offset",
    ] {
        let mut s = sketcher();
        draw_line(&mut s, (0.0, 3.0), (10.0, 3.0));
        s.click_empty();
        assert!(s.run(id), "{id}");
        assert_eq!(s.active_id(), Some(id));
        assert_eq!(s.error, None);
        assert_eq!(s.notice, None);
        let fields = s.dialog().expect("the dialog opens at once");
        assert!(matches!(
            fields[0].value,
            FieldValue::Slot {
                filled: None,
                active: true
            }
        ));
        // Offset also takes edges of the solid.
        let filter = if id == "offset" {
            crate::command::SelFilter::SketchGeometryOrEdge
        } else {
            crate::command::SelFilter::SketchGeometry
        };
        assert_eq!(s.request().pick, Some(filter));
        s.ok();
        assert_eq!(s.error, Some("err_modify_elements"));
        assert_eq!(s.active_id(), Some(id), "the dialog stays open");
        s.cancel();
        assert_eq!(s.active_id(), None);
        assert_eq!(ids(&s).len(), 1);
    }
}

#[test]
fn mirror_makes_a_copy_tied_to_the_original_by_symmetry() {
    let mut s = sketcher();
    let l = draw_line(&mut s, (3.0, 1.0), (8.0, 4.0));
    s.run("circle");
    s.point(v(5.0, -6.0), 0.0);
    s.point(v(7.0, -6.0), 0.0);
    let c = *ids(&s).last().unwrap();
    s.click_element(l, false);
    s.click_element(c, true);
    assert!(s.run("mirror"));
    assert_eq!(field(&s, "f_count"), FieldValue::Count(2));
    assert_eq!(s.prompt(), "Select a line or an axis as the mirror line");
    assert!(matches!(
        field(&s, "f_axis"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    ));
    s.ok();
    assert_eq!(s.error, Some("err_modify_axis"));
    s.click_point(Ref::V_AXIS, false);
    assert!(matches!(
        field(&s, "f_axis"),
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    ));
    assert_eq!(s.rubber().len(), 2, "the mirror image is shown");
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    assert_eq!(ids(&s).len(), 4);
    let (l2, c2) = (ids(&s)[2], ids(&s)[3]);
    assert_eq!(line(&s, l2), (v(-3.0, 1.0), v(-8.0, 4.0)));
    assert!(
        matches!(curve(&s, c2), SketchEntity::Circle { center, radius }
        if near(center, v(-5.0, -6.0)) && (radius - 2.0).abs() < 1e-9)
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Symmetric { .. })),
        2
    );
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Equal { .. })), 0);
    assert_eq!(redundant(&s), 0, "{:?}", s.sketch_solved);
    assert_consistent(&s);
    // The copy follows the original when it is edited.
    s.drag_start();
    s.drag(&[crate::constrain::Drag {
        point: Ref::end(l),
        to: v(9.0, 5.0),
    }]);
    s.drag_end();
    assert!(near(line(&s, l2).1, v(-9.0, 5.0)), "{:?}", line(&s, l2));
    // One undo step undoes the drag, one more the mirror.
    s.run("undo");
    s.run("undo");
    assert_eq!(ids(&s).len(), 2);
}

#[test]
fn mirror_about_a_drawn_line_and_with_an_arc_has_no_redundant_constraints() {
    let mut s = sketcher();
    s.run("arc");
    s.point(v(0.0, 5.0), 0.0);
    s.point(v(4.0, 5.0), 0.0);
    s.point(v(0.0, 9.0), 0.0);
    let a = *ids(&s).last().unwrap();
    let axis = draw_line(&mut s, (10.0, 0.0), (10.0, 20.0));
    assert!(s.run("mirror"));
    s.click_element(a, false);
    s.set_field(
        "f_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_element(axis, false);
    s.ok();
    assert_eq!(s.error, None);
    let copy = *ids(&s).last().unwrap();
    let (c, start, end, r, sweep) = arc(&s, copy);
    assert!(near(c, v(20.0, 5.0)) && (r - 4.0).abs() < 1e-9);
    let (_, _, _, _, original) = arc(&s, a);
    assert!((sweep - original).abs() < 1e-9);
    // Mirrored, so it runs from the image of the original's end.
    assert!(
        near(start, v(20.0, 9.0)) && near(end, v(16.0, 5.0)),
        "{start:?} {end:?}"
    );
    assert_eq!(redundant(&s), 0, "{:?}", s.sketch_solved);
    assert_consistent(&s);
}

#[test]
fn symmetry_moves_the_elements_and_drops_what_tied_them_to_what_stays() {
    let mut s = sketcher();
    // Off the V axis: a point on it lies on the axis.
    let a = draw_line(&mut s, (1.0, 2.0), (10.0, 2.0));
    let b = draw_line(&mut s, (10.0, 2.0), (10.0, 8.0));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        1,
        "the second line starts where the first ends"
    );
    s.click_element(a, false);
    s.click_element(b, true);
    assert!(s.run("symmetry"));
    s.click_point(Ref::H_AXIS, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 2, "moved, not copied");
    assert_eq!(line(&s, a), (v(1.0, -2.0), v(10.0, -2.0)));
    assert_eq!(line(&s, b), (v(10.0, -2.0), v(10.0, -8.0)));
    // Both moved: their joint and their directions stay.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        1
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        1
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Vertical { .. })),
        1
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
    assert_consistent(&s);
    // Only one moves: the joint with the other is cut.
    s.run("undo");
    s.click_empty();
    s.click_element(b, false);
    s.run("symmetry");
    s.click_point(Ref::H_AXIS, false);
    s.ok();
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        0
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
}

/// The rectangle and a free line 20 to its right, with the distance from
/// the rectangle's right side to the line: an external dimension.
fn rectangle_beside_a_line(s: &mut Session) -> Vec<ElementId> {
    let r = rectangle(s, 40.0, 20.0);
    let free = draw_line(s, (60.0, 0.0), (60.0, 20.0));
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let kind = crate::constrain::on_current_branch(
        sk,
        ConstraintKind::Distance {
            a: Ref::curve(r[1]),
            b: Ref::curve(free),
            value: 20.0,
            side: 1,
        },
    );
    sk.constrain(kind);
    s.click_empty();
    r
}

/// The values of the dimensions from the rectangle's right side to the
/// free line, sorted.
fn outside_distances(s: &Session) -> Vec<f64> {
    let mut out: Vec<f64> = kinds(s)
        .iter()
        .filter_map(|k| match k {
            ConstraintKind::Distance { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

/// Translate's Keep external constraints keeps a dimension to what stays and
/// measures it again; a geometric tie that no longer holds (the corner on the
/// origin) still goes. Off (the default) drops both.
#[test]
fn translate_keeps_external_dimensions_when_asked_and_revalues_them() {
    for (keep, duplicate) in [(false, false), (true, false), (true, true)] {
        let mut s = sketcher();
        let r = rectangle_beside_a_line(&mut s);
        for id in &r {
            s.click_element(*id, true);
        }
        assert!(s.run("translate"));
        assert_eq!(field(&s, "f_keep_internal"), FieldValue::Bool(true));
        assert_eq!(field(&s, "f_keep_external"), FieldValue::Bool(false));
        s.set_field("f_duplicate", FieldValue::Bool(duplicate));
        s.set_field("f_keep_external", FieldValue::Bool(keep));
        s.set_field("f_length", FieldValue::Length(5.0));
        s.set_field("f_angle", FieldValue::Angle(0.0));
        s.ok();
        assert_eq!(s.error, None);
        let got = outside_distances(&s);
        let want: &[f64] = match (keep, duplicate) {
            (false, false) => &[],
            (true, false) => &[15.0],
            // The original keeps its 20, the copy gets its own 15.
            _ => &[15.0, 20.0],
        };
        assert_eq!(
            got.len(),
            want.len(),
            "keep {keep}, duplicate {duplicate}: {got:?}"
        );
        for (g, w) in got.iter().zip(want) {
            assert!(
                (g - w).abs() < 1e-9,
                "keep {keep}, duplicate {duplicate}: {got:?}"
            );
        }
        let at_origin = count(
            &s,
            |k| matches!(k, ConstraintKind::Coincident { b, .. } if *b == Ref::ORIGIN),
        );
        assert_eq!(at_origin, usize::from(duplicate), "only the original's tie");
        assert_ne!(solved(&s).0, Status::Inconsistent);
        assert_consistent(&s);
    }
}

/// Keep internal constraints off: the moved rectangle loses its own
/// dimensions and its H / V, a copy gets none of them.
#[test]
fn translate_without_internal_constraints_moves_bare_geometry() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    for id in &r {
        s.click_element(*id, true);
    }
    assert!(s.run("translate"));
    s.set_field("f_keep_internal", FieldValue::Bool(false));
    s.set_field("f_length", FieldValue::Length(50.0));
    s.set_field("f_angle", FieldValue::Angle(0.0));
    s.ok();
    assert_eq!(s.error, None);
    // The copy is bare; the original keeps everything.
    assert_eq!(ids(&s).len(), 8);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Length { .. })), 2);
    let copies = &ids(&s)[4..];
    let on_copy = kinds(&s)
        .iter()
        .filter(|k| {
            k.refs()
                .iter()
                .any(|r| r.element().is_some_and(|id| copies.contains(&id)))
        })
        .count();
    assert_eq!(on_copy, 0);
}

/// Rotate and Scale have Constraint conservation (off by default): on, a
/// scaled rectangle keeps its distance to the free line, measured again.
#[test]
fn scale_with_constraint_conservation_keeps_the_outside_dimension() {
    let mut s = sketcher();
    let r = rectangle_beside_a_line(&mut s);
    for id in &r {
        s.click_element(*id, true);
    }
    assert!(s.run("scale"));
    assert_eq!(field(&s, "f_conservation"), FieldValue::Bool(false));
    s.set_field("f_conservation", FieldValue::Bool(true));
    s.set_field("f_cx", FieldValue::Length(0.0));
    s.set_field("f_cy", FieldValue::Length(0.0));
    s.set_field("f_factor", FieldValue::Number(1.25));
    s.ok();
    assert_eq!(s.error, None);
    // The right side moves from x 40 to x 50: 10 to the line.
    let got = outside_distances(&s);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!((got[0] - 10.0).abs() < 1e-9, "{got:?}");
    assert!(s.run("rotate"));
    assert_eq!(field(&s, "f_conservation"), FieldValue::Bool(false));
    s.cancel();
}

#[test]
fn translate_by_typed_values_and_by_two_clicks() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    for id in &r {
        s.click_element(*id, true);
    }
    assert!(s.run("translate"));
    // Duplicate is on by default; these move.
    s.set_field("f_duplicate", FieldValue::Bool(false));
    assert_eq!(field(&s, "f_count"), FieldValue::Count(4));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_angle", FieldValue::Angle(PI / 2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    assert_eq!(ids(&s).len(), 4);
    assert!(near(line(&s, r[0]).0, v(0.0, 10.0)));
    assert!(near(line(&s, r[0]).1, v(40.0, 10.0)));
    // The tie to the origin is cut; the shape stays a rectangle with its size.
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Coincident { b, .. } if *b == Ref::ORIGIN)
        ),
        0
    );
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Length { .. })), 2);
    assert_eq!(solved(&s), (Status::Under, 2));
    assert_consistent(&s);

    // By two clicks, and with the elements clicked after the start.
    s.run("undo");
    s.click_empty();
    assert!(s.run("translate"));
    // Duplicate is on by default; these move.
    s.set_field("f_duplicate", FieldValue::Bool(false));
    for id in &r {
        s.click_element(*id, false);
    }
    // A pick adds to the box, a second pick of the same element removes it.
    assert_eq!(field(&s, "f_count"), FieldValue::Count(4));
    s.point(v(1.0, 1.0), 0.0);
    s.hover(v(4.0, 5.0), 0.0);
    assert_eq!(s.rubber().len(), 4);
    s.point(v(4.0, 5.0), 0.0);
    assert_eq!(field(&s, "f_length"), FieldValue::Length(5.0));
    assert!(
        matches!(field(&s, "f_angle"), FieldValue::Angle(a) if (a - (4.0f64).atan2(3.0)).abs() < 1e-9)
    );
    s.ok();
    assert!(near(line(&s, r[0]).0, v(3.0, 4.0)));
}

#[test]
fn translate_in_duplicate_mode_makes_instances_that_keep_their_constraints() {
    let mut s = sketcher();
    // Off the axes: a line on them lies on the axis instead.
    let a = draw_line(&mut s, (1.0, 1.0), (11.0, 1.0));
    s.click_element(a, false);
    assert!(s.run("translate"));
    s.set_field("f_duplicate", FieldValue::Bool(true));
    s.set_field(
        "f_instances",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 500,
        },
    );
    s.set_field("f_length", FieldValue::Length(5.0));
    s.set_field("f_angle", FieldValue::Angle(PI / 2.0));
    assert_eq!(s.rubber().len(), 3);
    s.ok();
    assert_eq!(ids(&s).len(), 4);
    assert_eq!(line(&s, a), (v(1.0, 1.0), v(11.0, 1.0)));
    let last = line(&s, ids(&s)[3]);
    assert!(
        near(last.0, v(1.0, 16.0)) && near(last.1, v(11.0, 16.0)),
        "{last:?}"
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        4,
        "every copy is level too"
    );
    assert_consistent(&s);
    s.run("undo");
    assert_eq!(ids(&s).len(), 1);
}

#[test]
fn rotate_turns_the_elements_about_a_centre_and_drops_what_no_longer_holds() {
    let mut s = sketcher();
    let a = draw_line(&mut s, (10.0, 0.0), (20.0, 0.0));
    s.click_element(a, false);
    assert!(s.run("rotate"));
    // Duplicate is on by default; these move.
    s.set_field("f_duplicate", FieldValue::Bool(false));
    s.point(v(10.0, 0.0), 0.0);
    assert_eq!(field(&s, "f_cx"), FieldValue::Length(10.0));
    s.set_field("f_angle", FieldValue::Angle(PI / 2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(near(line(&s, a).0, v(10.0, 0.0)));
    assert!(near(line(&s, a).1, v(10.0, 10.0)));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        0,
        "no longer level"
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
    assert_consistent(&s);
}

#[test]
fn rotate_picks_its_centre_from_a_point_of_the_sketch_and_can_duplicate() {
    let mut s = sketcher();
    let a = draw_line(&mut s, (10.0, 0.0), (20.0, 0.0));
    s.click_element(a, false);
    assert!(s.run("rotate"));
    s.click_point(Ref::ORIGIN, false);
    assert!(matches!(
        field(&s, "f_center"),
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    ));
    s.set_field("f_duplicate", FieldValue::Bool(true));
    s.set_field(
        "f_instances",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 500,
        },
    );
    s.set_field("f_angle", FieldValue::Angle(PI / 2.0));
    s.ok();
    assert_eq!(ids(&s).len(), 3);
    assert!(near(line(&s, ids(&s)[1]).0, v(0.0, 10.0)));
    assert!(near(line(&s, ids(&s)[2]).1, v(-20.0, 0.0)));
}

#[test]
fn scale_resizes_about_a_centre_and_the_dimensions_follow() {
    let mut s = sketcher();
    s.run("circle");
    s.point(v(10.0, 0.0), 0.0);
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    let c = *ids(&s).last().unwrap();
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Radius { .. })), 1);
    s.click_element(c, false);
    assert!(s.run("scale"));
    s.click_point(Ref::ORIGIN, false);
    s.set_field("f_factor", FieldValue::Number(2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(
        matches!(curve(&s, c), SketchEntity::Circle { center, radius }
        if near(center, v(20.0, 0.0)) && (radius - 6.0).abs() < 1e-9)
    );
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Radius { value, .. } if (*value - 6.0).abs() < 1e-9)
        ),
        1,
        "the radius dimension shows the new size"
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
    // A factor that changes nothing, or is not positive, is refused.
    s.run("scale");
    s.click_element(c, false);
    s.set_field("f_factor", FieldValue::Number(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_modify_value"));
}

#[test]
fn offset_makes_a_parallel_line_with_its_distance_and_a_concentric_circle() {
    let mut s = sketcher();
    let l = draw_line(&mut s, (0.0, 0.0), (10.0, 0.0));
    s.click_element(l, false);
    assert!(s.run("offset"));
    // A click says which side, and how far when no distance was typed.
    s.point(v(5.0, 8.0), 0.0);
    assert_eq!(field(&s, "f_distance"), FieldValue::Length(8.0));
    assert_eq!(
        s.rubber(),
        vec![SketchEntity::Line {
            a: v(0.0, 8.0),
            b: v(10.0, 8.0)
        }]
    );
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(5.0, 20.0), 0.0);
    assert_eq!(
        field(&s, "f_distance"),
        FieldValue::Length(3.0),
        "the typed distance stays"
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 2);
    assert_eq!(line(&s, ids(&s)[1]), (v(0.0, 3.0), v(10.0, 3.0)));
    // One offset constraint keeps the copy parallel at the distance.
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Offset { value, links } if (*value - 3.0).abs() < 1e-9 && links.len() == 1)
        ),
        1
    );
    assert_eq!(redundant(&s), 0);
    assert_consistent(&s);

    // The other side with the click below; and a circle, outwards and inwards.
    s.click_empty();
    s.click_element(l, false);
    s.run("offset");
    s.point(v(5.0, -2.0), 0.0);
    s.ok();
    assert_eq!(
        line(&s, *ids(&s).last().unwrap()),
        (v(0.0, -2.0), v(10.0, -2.0))
    );

    let mut s = sketcher();
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(5.0, 0.0), 0.0);
    let c = *ids(&s).last().unwrap();
    s.click_element(c, false);
    s.run("offset");
    s.set_field("f_distance", FieldValue::Length(2.0));
    s.point(v(30.0, 0.0), 0.0);
    s.ok();
    assert!(
        matches!(curve(&s, *ids(&s).last().unwrap()), SketchEntity::Circle { radius, .. } if (radius - 7.0).abs() < 1e-9)
    );
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Offset { .. })), 1);
    s.run("undo");
    s.click_element(c, false);
    s.run("offset");
    s.set_field("f_distance", FieldValue::Length(2.0));
    s.point(v(1.0, 0.0), 0.0);
    s.ok();
    assert!(
        matches!(curve(&s, *ids(&s).last().unwrap()), SketchEntity::Circle { radius, .. } if (radius - 3.0).abs() < 1e-9)
    );
    assert_consistent(&s);
}

#[test]
fn modify_dialogs_repeat_while_sticky() {
    let mut s = sketcher();
    let l = draw_line(&mut s, (0.0, 0.0), (10.0, 0.0));
    s.click_element(l, false);
    assert!(s.run_sticky("translate"));
    // Duplicate is on by default; these move.
    s.set_field("f_duplicate", FieldValue::Bool(false));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.active_id(), Some("translate"), "it starts again, empty");
    assert_eq!(field(&s, "f_count"), FieldValue::Count(0));
    s.cancel();
}

// ---- Conformance of sketch operations --------------------------------------

#[test]
fn translate_and_rotate_start_in_duplicate_mode_and_scale_has_no_instances() {
    // Duplicate mode is on by default for Translate and Rotate; Scale has no
    // Instance(s).
    for (id, duplicate, instances) in [
        ("translate", true, true),
        ("rotate", true, true),
        ("scale", false, false),
    ] {
        let mut s = sketcher();
        draw_line(&mut s, (0.0, 3.0), (10.0, 3.0));
        s.click_empty();
        assert!(s.run(id), "{id}");
        assert_eq!(
            field(&s, "f_duplicate"),
            FieldValue::Bool(duplicate),
            "{id}"
        );
        let has_instances = s.dialog().unwrap().iter().any(|f| f.key == "f_instances");
        assert_eq!(has_instances, instances, "{id}");
        s.cancel();
    }
}

#[test]
fn symmetry_keeps_an_end_on_its_axis() {
    // A tie to the symmetry axis that still holds is kept.
    let mut s = sketcher();
    let axis = draw_line(&mut s, (20.0, -10.0), (20.0, 10.0));
    let a = draw_line(&mut s, (20.0, 2.0), (10.0, 2.0));
    let sk = s.cx.active_sketch.unwrap();
    let on_axis = ConstraintKind::Coincident {
        a: Ref::start(a),
        b: Ref::curve(axis),
    };
    if !kinds(&s).contains(&on_axis) {
        s.cx.doc.sketch_mut(sk).unwrap().constrain(on_axis.clone());
    }
    s.click_empty();
    s.click_element(a, false);
    assert!(s.run("symmetry"));
    s.click_element(axis, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(line(&s, a), (v(20.0, 2.0), v(30.0, 2.0)));
    assert!(kinds(&s).contains(&on_axis), "{:#?}", kinds(&s));
    assert_ne!(solved(&s).0, Status::Inconsistent);
}

#[test]
fn exit_workbench_returns_to_the_workbench_the_sketch_was_entered_from() {
    // The caller is remembered; Part Design when none is known.
    let mut s = sketcher();
    let sk = s.cx.active_sketch.unwrap();
    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.workbench, crate::workbench::WorkbenchId::PartDesign);
    s.cx.workbench = crate::workbench::WorkbenchId::Assembly;
    s.cx.enter_sketch(sk);
    assert_eq!(s.cx.workbench, crate::workbench::WorkbenchId::Sketcher);
    s.cx.exit_sketch();
    assert_eq!(s.cx.workbench, crate::workbench::WorkbenchId::Assembly);
}

// ---- The trim modes of Corner and Chamfer -----------------------------------

fn corner_trim(s: &mut Session, selected: usize) {
    s.set_field(
        "sk_corner_trim",
        FieldValue::Choice {
            options: &crate::commands::corner::TRIM_MODES,
            selected,
        },
    );
}

/// A typed 5 mm corner at the rectangle's (40, 0) corner in trim mode
/// `mode`: the session, the rectangle's sides and the new arc.
fn rounded_in_mode(mode: usize) -> (Session, Vec<ElementId>, ElementId) {
    let mut s = sketcher();
    let r = rectangle(&mut s, 40.0, 20.0);
    assert!(s.run("corner"));
    corner_trim(&mut s, mode);
    s.click_element(r[0], false);
    s.click_element(r[1], false);
    lock(&mut s, "lf_radius", FieldValue::Length(5.0));
    assert_eq!(s.active_id(), None);
    let joint = ids(&s)
        .into_iter()
        .find(|id| matches!(curve(&s, *id), SketchEntity::Arc { .. }))
        .expect("an arc");
    (s, r, joint)
}

#[test]
fn trim_first_element_cuts_only_the_first_pick() {
    let (s, r, joint) = rounded_in_mode(1);
    assert!(near(line(&s, r[0]).1, v(35.0, 0.0)));
    assert!(
        near(line(&s, r[1]).0, v(40.0, 0.0)),
        "the second stays whole"
    );
    let (c, _, _, radius, _) = arc(&s, joint);
    assert!(near(c, v(35.0, 5.0)) && (radius - 5.0).abs() < 1e-6);
    assert_eq!(s.error, None);
}

#[test]
fn no_trim_leaves_both_elements_whole_and_the_mode_comes_back() {
    let (mut s, r, _) = rounded_in_mode(2);
    assert!(near(line(&s, r[0]).1, v(40.0, 0.0)));
    assert!(near(line(&s, r[1]).0, v(40.0, 0.0)));
    assert_eq!(ids(&s).len(), 5);
    assert!(s.run("corner"));
    let rows = s.tool_settings().expect("settings").rows;
    assert!(matches!(
        rows[0].value,
        FieldValue::Choice { selected: 2, .. }
    ));
}

#[test]
fn construction_lines_trim_keeps_the_cut_off_parts_as_construction() {
    let (s, r, _) = rounded_in_mode(4);
    assert!(near(line(&s, r[0]).1, v(35.0, 0.0)));
    let rests = elements(&s)
        .into_iter()
        .filter(|e| {
            e.role == crate::sketch::ElementRole::Construction
                && matches!(e.curve, SketchEntity::Line { .. })
        })
        .count();
    assert_eq!(rests, 2);
    assert_eq!(s.error, None);
}

#[test]
fn construction_lines_no_trim_keeps_the_whole_elements_as_construction() {
    let (s, r, _) = rounded_in_mode(5);
    assert!(near(line(&s, r[0]).1, v(35.0, 0.0)));
    let whole = elements(&s)
        .into_iter()
        .filter(|e| e.role == crate::sketch::ElementRole::Construction)
        .filter(|e| match e.curve {
            SketchEntity::Line { a, b } => near(a, v(0.0, 0.0)) && near(b, v(40.0, 0.0)),
            _ => false,
        })
        .count();
    assert_eq!(whole, 1);
}

// ---- The modes of Quick Trim and Trim ----------------------------------------

fn tool_mode(s: &mut Session, key: &str, options: &'static [&'static str], selected: usize) {
    s.set_field(key, FieldValue::Choice { options, selected });
}

#[test]
fn rubber_out_keeps_only_the_clicked_piece() {
    let mut s = sketcher();
    let (a, b) = cross(&mut s);
    assert!(s.run("quick_trim"));
    tool_mode(
        &mut s,
        "sk_quick_trim_mode",
        &crate::commands::trim::QUICK_MODES,
        1,
    );
    s.point(v(5.0, 0.0), 0.0);
    assert_eq!(line(&s, a), (v(0.0, 0.0), v(10.0, 0.0)));
    assert_eq!(line(&s, b), (v(0.0, -10.0), v(0.0, 10.0)));
    assert_eq!(ids(&s).len(), 2);
    assert_consistent(&s);
}

#[test]
fn break_and_keep_splits_at_the_crossing_and_keeps_every_piece() {
    let mut s = sketcher();
    let (a, _) = cross(&mut s);
    assert!(s.run("quick_trim"));
    tool_mode(
        &mut s,
        "sk_quick_trim_mode",
        &crate::commands::trim::QUICK_MODES,
        2,
    );
    s.point(v(5.0, 0.0), 0.0);
    assert_eq!(ids(&s).len(), 3);
    assert_eq!(line(&s, a), (v(-10.0, 0.0), v(0.0, 0.0)));
    let new = *ids(&s).last().unwrap();
    assert_eq!(line(&s, new), (v(0.0, 0.0), v(10.0, 0.0)));
    assert_consistent(&s);
    // The mode comes back with the next Quick Trim.
    assert!(s.run("quick_trim"));
    let rows = s.tool_settings().expect("settings").rows;
    assert!(matches!(
        rows[0].value,
        FieldValue::Choice { selected: 2, .. }
    ));
}

#[test]
fn trim_first_element_leaves_the_second_whole() {
    let mut s = sketcher();
    let (a, b) = cross(&mut s);
    assert!(s.run("trim"));
    tool_mode(
        &mut s,
        "sk_trim_mode",
        &crate::commands::trim::TRIM_MODES,
        1,
    );
    s.point(v(-5.0, 0.0), 0.0);
    s.point(v(0.0, -5.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(line(&s, a), (v(-10.0, 0.0), v(0.0, 0.0)));
    assert_eq!(line(&s, b), (v(0.0, -10.0), v(0.0, 10.0)));
    assert_consistent(&s);
}

// ---- Rotate by the centre, a reference point and the angle point ------------

#[test]
fn rotate_takes_the_centre_a_reference_point_and_the_angle_point() {
    let mut s = sketcher();
    let a = draw_line(&mut s, (10.0, 0.0), (20.0, 0.0));
    s.click_element(a, false);
    assert!(s.run("rotate"));
    s.set_field("f_duplicate", FieldValue::Bool(false));
    s.point(v(0.0, 0.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Click a reference point, then the angle point, or type the angle, then press OK"
    );
    s.point(v(5.0, 0.0), 0.0);
    s.point(v(0.0, 7.0), 0.0);
    assert!(matches!(field(&s, "f_angle"), FieldValue::Angle(t) if (t - PI / 2.0).abs() < 1e-9));
    s.ok();
    assert_eq!(s.error, None);
    let (p, q) = line(&s, a);
    assert!(near(p, v(0.0, 10.0)) && near(q, v(0.0, 20.0)), "{p} {q}");
}
