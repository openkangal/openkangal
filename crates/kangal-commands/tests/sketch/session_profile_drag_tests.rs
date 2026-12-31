// SPDX-License-Identifier: AGPL-3.0-or-later
//! Profile: the drag from the end of the chain that draws a tangent arc,
//! and options that change the next segment without ending the
//! command.

use crate::session::Session;
use crate::sketch::{ConstraintKind, Element, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn elements(s: &Session) -> Vec<Element> {
    sketch(s).elements.clone()
}

fn count(s: &Session, f: impl Fn(&ConstraintKind) -> bool) -> usize {
    sketch(s).constraints.iter().filter(|c| f(&c.kind)).count()
}

/// The selected index of Profile's segment row in its settings window.
fn segment(s: &Session) -> Option<usize> {
    match s.tool_settings()?.field("profile_segment")?.value {
        crate::command::FieldValue::Choice { selected, .. } => Some(selected),
        _ => None,
    }
}

/// Press at `from`, move through `to` and release there, like a mouse drag.
fn drag(s: &mut Session, from: DVec2, to: DVec2, tol: f64) -> bool {
    if !s.command_drag_start(from, tol) {
        return false;
    }
    for k in 1..=5 {
        s.hover(from.lerp(to, k as f64 / 5.0), tol);
    }
    s.command_drag_end(to, tol);
    true
}

fn tangents(s: &Session) -> usize {
    count(s, |k| matches!(k, ConstraintKind::Tangent { .. }))
}

#[test]
fn dragging_from_the_end_of_a_profile_draws_a_tangent_arc_then_lines_again() {
    let mut s = sketcher();
    assert!(s.run("profile"));
    s.point(v(0.0, 0.0), 0.0);
    // Before the first segment there is no direction: a drag means nothing.
    assert!(!s.command_drag_start(v(0.0, 0.0), 0.5));
    s.point(v(30.0, 0.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Click the next point, or drag from the last point to draw a tangent arc; \
         click the first point or double-click to end"
    );
    // A drag away from the end is not taken.
    assert!(!s.command_drag_start(v(10.0, 10.0), 0.5));
    // From the end (within the pick distance): a tangent arc follows the cursor.
    assert!(s.command_drag_start(v(30.2, 0.1), 0.5));
    assert_eq!(s.checked("profile_tangent_arc"), Some(true));
    assert_eq!(
        s.prompt(),
        "Release the button at the end of the tangent arc"
    );
    s.hover(v(30.0, 10.0), 0.0);
    assert!(matches!(s.rubber()[..], [SketchEntity::Arc { .. }]));
    s.command_drag_end(v(30.0, 10.0), 0.0);
    assert_eq!(s.active_id(), Some("profile"));
    let e = elements(&s);
    assert_eq!(e.len(), 2);
    match e[1].curve.clone() {
        SketchEntity::Arc { center, .. } => assert!(center.distance(v(30.0, 5.0)) < 1e-9),
        other => panic!("not an arc: {other:?}"),
    }
    assert_eq!(tangents(&s), 1);
    // The start on the origin, the joint, and the end of the line on the H
    // axis it was clicked on.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        3
    );
    // After the arc the profile goes on with a line. It is free, but
    // clicked along the arc's end direction it is held tangent.
    assert_eq!(s.checked("profile_line"), Some(true));
    s.point(v(0.0, 10.0), 0.0);
    let e = elements(&s);
    assert!(matches!(e[2].curve, SketchEntity::Line { .. }));
    assert_eq!(tangents(&s), 2);
    // Another drag closes the profile on its first point, which ends it.
    assert!(drag(&mut s, v(0.0, 10.0), v(0.0, 0.0), 0.5));
    assert_eq!(s.active_id(), None, "closing on the first point ends it");
    let e = elements(&s);
    assert_eq!(e.len(), 4);
    assert!(matches!(e[3].curve, SketchEntity::Arc { .. }));
    // The closing join is implied by the two horizontal lines and the
    // tangent start of the arc, so no redundant tangency is added there.
    assert_eq!(tangents(&s), 3);
    let summary = crate::commands::summarize(sketch(&s));
    assert_eq!((summary.closed_profiles, summary.open_ends), (1, 0));
    // The whole chain, drags included, is one undo step.
    s.run("undo");
    assert!(elements(&s).is_empty());
}

#[test]
fn esc_during_a_drag_ends_the_profile_and_keeps_what_was_drawn() {
    let mut s = sketcher();
    s.run("profile");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(20.0, 0.0), 0.0);
    assert!(s.command_drag_start(v(20.0, 0.0), 0.5));
    s.hover(v(25.0, 5.0), 0.0);
    s.cancel();
    assert_eq!(s.active_id(), None);
    // The release after Esc changes nothing.
    s.command_drag_end(v(25.0, 5.0), 0.0);
    assert_eq!(elements(&s).len(), 1);
    assert!(s.rubber().is_empty());
}

#[test]
fn a_drag_released_at_once_adds_nothing_and_one_on_the_tangent_a_line() {
    let mut s = sketcher();
    s.run("profile");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(20.0, 0.0), 0.0);
    // Released where it started: nothing is added, Profile still runs.
    assert!(s.command_drag_start(v(20.0, 0.0), 0.5));
    s.command_drag_end(v(20.0, 0.0), 0.0);
    assert_eq!(elements(&s).len(), 1);
    assert_eq!(s.active_id(), Some("profile"));
    assert_eq!(s.checked("profile_line"), Some(true));
    // On the tangent itself no arc exists: the segment is a line.
    assert!(drag(&mut s, v(20.0, 0.0), v(35.0, 0.0), 0.5));
    assert!(matches!(elements(&s)[1].curve, SketchEntity::Line { .. }));
}

#[test]
fn commands_without_drags_ignore_them_and_options_do_not_end_profile() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    assert!(!s.command_drag_start(v(0.0, 0.0), 0.5));
    assert_eq!(s.active_id(), Some("line"));
    s.cancel();
    // No command: nothing to take a drag.
    assert!(!s.command_drag_start(v(0.0, 0.0), 0.5));
    assert!(s.tool_settings().is_none());

    s.run("profile");
    assert_eq!(segment(&s), Some(0), "Line first");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(20.0, 0.0), 0.0);
    for id in ["profile_arc_3pt", "profile_tangent_arc"] {
        assert!(s.run(id));
        assert_eq!(s.active_id(), Some("profile"), "{id} does not end Profile");
        assert_eq!(s.checked(id), Some(true));
    }
    s.point(v(20.0, 10.0), 0.0);
    assert!(matches!(elements(&s)[1].curve, SketchEntity::Arc { .. }));
    // After the arc the option is back on Line.
    assert_eq!(segment(&s), Some(0));
    // A three point arc too returns to Line.
    s.run("profile_arc_3pt");
    s.point(v(15.0, 15.0), 0.0);
    s.point(v(10.0, 10.0), 0.0);
    assert!(matches!(elements(&s)[2].curve, SketchEntity::Arc { .. }));
    assert_eq!(s.checked("profile_line"), Some(true));
    s.cancel();
    assert!(s.tool_settings().is_none());
}
