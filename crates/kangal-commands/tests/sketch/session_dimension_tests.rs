// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch dimensions (docs/design/sketch-dimensions.md): a dimension of two
//! elements follows the cursor after the second pick and a click places it, as
//! one of a single element does; whatever else ends the command leaves it where
//! the view puts it. A placed value is kept relative to the geometry it
//! measures, so it moves with it through value edits, drags, saving, opening
//! and replay.

use crate::command::FieldValue;
use crate::constrain::Drag;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::{Constraint, ConstraintKind, ElementId, Ref, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn near(a: DVec2, b: DVec2) {
    assert!(a.distance(b) < 1e-6, "{a} is not {b}");
}

/// A bracket plate drawn with the tools on the xy plane: an L outline
/// 60 x 40 with a 30 x 20 notch at the top right, and a 6 mm hole at
/// (15, 10). Returns the sketch, its six lines (bottom first, counter-
/// clockwise) and the hole.
fn bracket(s: &mut Session) -> (FeatureId, [ElementId; 6], ElementId) {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    let corners = [
        v(0.0, 0.0),
        v(60.0, 0.0),
        v(60.0, 20.0),
        v(30.0, 20.0),
        v(30.0, 40.0),
        v(0.0, 40.0),
    ];
    let mut lines = Vec::new();
    for i in 0..6 {
        assert!(s.run("line"));
        s.point(corners[i], 0.5);
        s.point(corners[(i + 1) % 6], 0.5);
        lines.push(s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id);
    }
    assert!(s.run("circle"));
    s.point(v(15.0, 10.0), 0.0);
    s.point(v(18.0, 10.0), 0.0);
    let hole = s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id;
    s.cancel();
    (sketch, lines.try_into().unwrap(), hole)
}

/// The newest dimension (a distance between lines comes with the
/// parallelism it implies, made after it).
fn last(s: &Session, sketch: FeatureId) -> Constraint {
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .iter()
        .rev()
        .find(|c| c.kind.value().is_some())
        .unwrap()
        .clone()
}

fn count(s: &Session, sketch: FeatureId) -> usize {
    s.cx.doc.sketch(sketch).unwrap().constraints.len()
}

fn label_at(s: &Session, sketch: FeatureId, c: &Constraint) -> Option<DVec2> {
    let sk = s.cx.doc.sketch(sketch).unwrap();
    sk.constraint(c.id).unwrap().label_point(sk)
}

fn line(s: &Session, sketch: FeatureId, id: ElementId) -> (DVec2, DVec2) {
    match s.cx.doc.sketch(sketch).unwrap().element(id).unwrap().curve {
        SketchEntity::Line { a, b } => (a, b),
        _ => panic!("not a line"),
    }
}

fn circle(s: &Session, sketch: FeatureId, id: ElementId) -> (DVec2, f64) {
    match s.cx.doc.sketch(sketch).unwrap().element(id).unwrap().curve {
        SketchEntity::Circle { center, radius } => (center, radius),
        _ => panic!("not a circle"),
    }
}

/// Places a two-element dimension of `a` and `b` at `at` with the quick
/// Constraint command.
fn dimension(s: &mut Session, a: ElementId, b: ElementId, at: DVec2) {
    assert!(s.run("constraint"));
    s.click_element(a, false);
    s.click_element(b, false);
    s.hover(at, 0.0);
    s.point(at, 0.0);
    assert_eq!(s.active_id(), None);
}

#[test]
fn a_two_element_dimension_follows_the_cursor_and_a_click_places_it() {
    let mut s = Session::new();
    let (sketch, l, hole) = bracket(&mut s);
    let before = count(&s, sketch);
    // The width of the bracket: the two outer upright sides.
    assert!(s.run("constraint"));
    s.click_element(l[1], false);
    s.click_element(l[5], false);
    let c = last(&s, sketch);
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - 60.0).abs() < 1e-9),
        "{c:?}"
    );
    // Both upright already: no parallelism is added.
    assert_eq!(count(&s, sketch), before + 1, "made at the second pick");
    assert_eq!(s.active_id(), Some("constraint"));
    assert!(s.request().point && s.request().pick.is_none());
    // No cursor yet: the view draws it where it would put it.
    assert_eq!(s.placing_dimension(), None);
    for at in [v(30.0, -12.0), v(35.0, -15.0)] {
        s.hover(at, 0.0);
        let (kind, shown) = s.dimension_preview().expect("it follows the cursor");
        assert_eq!(kind, c.kind);
        assert_eq!(shown, at);
        assert_eq!(s.placing_dimension(), Some(c.id));
    }
    // A click on geometry places it too (every click places it).
    s.point(v(35.0, -15.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(s.placing_dimension(), None);
    near(label_at(&s, sketch, &c).unwrap(), v(35.0, -15.0));
    // Made and placed is one undo step.
    assert!(s.run("undo"));
    assert_eq!(count(&s, sketch), before);
    assert!(s.run("redo"));
    near(label_at(&s, sketch, &c).unwrap(), v(35.0, -15.0));

    // Two elements selected first, then the command: made at once, placed
    // by the click.
    s.click_element(l[3], false);
    s.click_element(l[5], true);
    assert!(s.run("constraint"));
    let c = last(&s, sketch);
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - 30.0).abs() < 1e-9)
    );
    assert_eq!(s.active_id(), Some("constraint"));
    s.hover(v(15.0, 46.0), 0.0);
    s.point(v(15.0, 46.0), 0.0);
    near(label_at(&s, sketch, &c).unwrap(), v(15.0, 46.0));

    // Two lines that meet: the angle, placed the same way.
    dimension(&mut s, l[0], l[1], v(52.0, 6.0));
    let c = last(&s, sketch);
    assert!(matches!(c.kind, ConstraintKind::Angle { .. }));
    near(label_at(&s, sketch, &c).unwrap(), v(52.0, 6.0));

    // Contact makes no dimension: done at the second pick.
    assert!(s.run("contact"));
    s.click_point(Ref::center(hole), false);
    s.click_point(Ref::ORIGIN, false);
    assert_eq!(s.active_id(), None);
}

#[test]
fn ending_a_placement_any_other_way_keeps_the_dimension_where_the_view_puts_it() {
    let mut s = Session::new();
    let (sketch, l, hole) = bracket(&mut s);
    // Esc: the dimension stays, at the automatic place.
    assert!(s.run("constraint"));
    s.click_element(l[0], false);
    s.click_element(l[2], false);
    s.hover(v(70.0, 10.0), 0.0);
    s.cancel();
    let c = last(&s, sketch);
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - 20.0).abs() < 1e-9)
    );
    assert_eq!(c.label, None);
    assert_eq!(s.active_id(), None);
    assert!(s.cx.selection.is_empty());

    // Another command: the same, and that command runs.
    assert!(s.run("constraint"));
    s.click_element(l[0], false);
    s.click_element(l[4], false);
    assert!(s.run("line"));
    assert_eq!(s.active_id(), Some("line"));
    let c = last(&s, sketch);
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - 40.0).abs() < 1e-9),
    );
    assert_eq!(c.label, None);
    s.cancel();

    // Leaving the sketch with a selection-first dimension still waiting.
    s.click_element(hole, false);
    s.click_point(Ref::ORIGIN, true);
    assert!(s.run("constraint"));
    let n = count(&s, sketch);
    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.active_sketch, None);
    assert_eq!(count(&s, sketch), n, "kept");
    assert!(matches!(
        last(&s, sketch).kind,
        ConstraintKind::Distance { .. }
    ));
}

#[test]
fn a_placed_value_moves_with_its_geometry() {
    let mut s = Session::new();
    let (sketch, l, hole) = bracket(&mut s);
    // The bottom's length, 10 mm below it at its middle.
    assert!(s.run("constraint"));
    s.click_element(l[0], false);
    s.point(v(30.0, -10.0), 0.0);
    let length = last(&s, sketch);
    // The hole's diameter (a full circle gets one), 4 mm beyond its rim, up
    // and right.
    assert!(s.run("constraint"));
    s.click_element(hole, false);
    let dir = v(1.0, 1.0).normalize();
    s.point(v(15.0, 10.0) + dir * 7.0, 0.0);
    let diameter = last(&s, sketch);
    assert!(matches!(diameter.kind, ConstraintKind::Diameter { .. }));
    // The bracket's height, left of it.
    dimension(&mut s, l[0], l[4], v(-12.0, 20.0));
    let height = last(&s, sketch);

    // A new length: the value stays 10 mm below the bottom's middle.
    s.edit_constraint(length.id);
    s.set_field("f_value", FieldValue::Length(80.0));
    s.ok();
    assert_eq!(s.error, None);
    let (a, b) = line(&s, sketch, l[0]);
    assert!((a.distance(b) - 80.0).abs() < 1e-6);
    near(
        label_at(&s, sketch, &length).unwrap(),
        (a + b) / 2.0 + v(0.0, -10.0),
    );

    // A new diameter, 10: the radius is 5, the value still 4 mm beyond the
    // rim, in the same direction.
    s.edit_constraint(diameter.id);
    s.set_field("f_value", FieldValue::Length(10.0));
    s.ok();
    let (c, r) = circle(&s, sketch, hole);
    assert!((r - 5.0).abs() < 1e-6);
    near(
        label_at(&s, sketch, &diameter).unwrap(),
        c + dir * (r + 4.0),
    );

    // The hole dragged: its value goes with it.
    assert!(s.drag_start());
    s.drag(&[Drag {
        point: Ref::center(hole),
        to: v(20.0, 14.0),
    }]);
    s.drag_end();
    let (moved, r) = circle(&s, sketch, hole);
    assert!(moved.distance(c) > 1.0, "the hole moved");
    near(
        label_at(&s, sketch, &diameter).unwrap(),
        moved + dir * (r + 4.0),
    );

    // A taller bracket: the height's value stays half way between the top
    // edge's middle and the bottom, 27 mm left of that, as it was placed.
    s.edit_constraint(height.id);
    s.set_field("f_value", FieldValue::Length(50.0));
    s.ok();
    let (ta, tb) = line(&s, sketch, l[4]);
    let (ba, _) = line(&s, sketch, l[0]);
    assert!((ta.y - ba.y - 50.0).abs() < 1e-6);
    let top = (ta + tb) / 2.0;
    let foot = v(top.x, ba.y);
    near(
        label_at(&s, sketch, &height).unwrap(),
        (top + foot) / 2.0 + v(-27.0, 0.0),
    );
}

#[test]
fn a_dragged_value_saves_opens_and_replays_where_it_was_put() {
    let mut s = Session::new();
    let (sketch, l, hole) = bracket(&mut s);
    dimension(&mut s, l[1], l[5], v(30.0, -12.0));
    let width = last(&s, sketch);
    assert!(s.run("constraint"));
    s.click_element(hole, false);
    s.point(v(24.0, 18.0), 0.0);
    let radius = last(&s, sketch);
    // The width's value dragged lower, as the view does.
    assert!(s.drag_start());
    s.drag_label(width.id, v(40.0, -20.0));
    s.drag_end();
    near(label_at(&s, sketch, &width).unwrap(), v(40.0, -20.0));

    let mut opened = Session::new();
    assert!(opened.opened(&s.document_text(), None));
    assert_eq!(opened.cx.doc.state, s.cx.doc.state);
    near(label_at(&opened, sketch, &width).unwrap(), v(40.0, -20.0));
    near(label_at(&opened, sketch, &radius).unwrap(), v(24.0, 18.0));

    let journal = crate::journal::Journal::parse(&s.journal().text()).unwrap();
    let mut replayed = Session::new();
    let result = replayed.replay(&journal);
    assert_eq!(result.failure, None);
    assert_eq!(replayed.cx.doc.state, s.cx.doc.state);
}

#[test]
fn the_sample_keeps_its_placed_values() {
    let text = include_str!("../../../kangal-core/tests/samples/placed_values.kpart");
    assert!(text.contains("\"Radial\"") && text.contains("\"Angular\""));
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert!(s.cx.build.errors.is_empty());
    // Every placed label reads back as the file holds it. (The part is not
    // compared with `whole_part` built today: a distance between lines adds no
    // Parallelism and a hole's dimension is a diameter.)
    let labels = |text: &str| -> Vec<(u64, serde_json::Value)> {
        let file: serde_json::Value = serde_json::from_str(text).unwrap();
        let mut out = Vec::new();
        for f in file["document"]["features"].as_array().unwrap() {
            if let Some(cs) = f["kind"]["Sketch"]["constraints"].as_array() {
                for c in cs {
                    out.push((c["id"].as_u64().unwrap(), c["label"].clone()));
                }
            }
        }
        out
    };
    let placed = labels(&text);
    assert!(
        placed.iter().filter(|l| !l.1.is_null()).count() >= 5,
        "{placed:?}"
    );
    assert_eq!(labels(&s.cx.doc.to_json_at(None)), placed);
}
