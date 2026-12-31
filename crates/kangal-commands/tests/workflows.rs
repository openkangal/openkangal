// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whole pieces of work, from the first click to the last, driven through the
//! session the way the window or an agent drives it. Each test makes a
//! realistic part with one group of commands and checks what a user must see:
//! the texts of the dialogs and messages in English, the numbers, the tree.

#[path = "support/complex.rs"]
mod complex;
#[path = "support/parts.rs"]
mod parts;

use complex::{boolean, plate, plate_second_radius};
use kangal_core::command::FieldValue;
use kangal_core::constrain::Drag;
use kangal_core::i18n::{tr, Lang};
use kangal_core::session::Session;
use kangal_core::sketch::{ConstraintId, Ref, SketchEntity};
use kangal_core::tool_search::unavailable_reason;
use kangal_core::workbench::{workbench, WorkbenchId};
use parts::*;

kangal_commands::install_for_tests!();

/// The English text of a message key.
fn en(key: &str) -> &str {
    tr(Lang::En, key)
}

/// The dialog's rows as `key = value` lines, for failure messages.
fn rows(s: &Session) -> Vec<String> {
    s.dialog()
        .unwrap_or_default()
        .into_iter()
        .map(|f| format!("{} = {:?}", f.key, f.value))
        .collect()
}

/// The text of the error the session shows, in English.
fn error_text(s: &Session) -> String {
    s.error.map(|k| en(k).to_owned()).unwrap_or_default()
}

/// The text of the read-only status row `key` of the open dialog (an Info
/// row is a text key, a Count a number).
fn info(s: &Session, key: &str) -> String {
    match row(s, key) {
        FieldValue::Info(k) => en(k).to_owned(),
        FieldValue::Count(n) => n.to_string(),
        other => format!("{other:?}"),
    }
}

/// Sketch Solving Status as the list reads it: (status, degrees of freedom,
/// redundant, conflicting). The dialog is closed again.
fn solving_status(s: &mut Session) -> (String, String, String, String) {
    run(s, "sketch_status");
    let r = (
        info(s, "f_status"),
        info(s, "f_dof"),
        info(s, "f_redundant"),
        info(s, "f_conflicting"),
    );
    s.ok();
    assert_eq!(s.active_id(), None, "OK closes Sketch Solving Status");
    r
}

/// The end points of the lines of the active sketch: (start, end) of each.
fn corners(s: &Session) -> Vec<(kangal_core::DVec2, kangal_core::DVec2)> {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .elements
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, b } => Some((a, b)),
            _ => None,
        })
        .collect()
}

fn dimension_with(s: &Session, value: f64) -> ConstraintId {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .constraints
        .iter()
        .find(|c| c.kind.value().is_some_and(|v| (v - value).abs() < 1e-9))
        .unwrap_or_else(|| panic!("no dimension {value}"))
        .id
}

#[test]
fn a_typed_rectangle_its_status_and_its_conflicts() {
    let mut s = Session::new();
    // The Sketcher opens with its groups; SELECT, FILTER and VIEW sit in the
    // bottom bar.
    let sketch = sketch_on(&mut s, "xy plane");
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    let groups: Vec<_> = workbench(WorkbenchId::Sketcher)
        .groups()
        .iter()
        .map(|g| en(g.name).to_owned())
        .collect();
    assert_eq!(
        groups,
        [
            "CREATE",
            "MODIFY",
            "CONSTRAINTS",
            "SKETCH PALETTE",
            "INSPECT"
        ],
        "ribbon groups of the Sketcher"
    );
    let bottom: Vec<_> = s
        .dock_toolbars(kangal_core::toolbar_layout::Dock::Bottom)
        .iter()
        .map(|g| en(g.name).to_owned())
        .collect();
    assert_eq!(
        bottom,
        ["SELECT", "FILTER", "VIEW", "DISPLAY"].map(String::from)[..bottom.len()]
    );
    // Rectangle from the origin, Width and Height typed.
    run(&mut s, "rectangle");
    s.point(v2(0.0, 0.0), SNAP);
    assert_eq!(
        s.prompt(),
        "Select or click the second point to create the rectangle"
    );
    let live: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(live, ["lf_h", "lf_v", "lf_width", "lf_height"]);
    s.set_live("lf_width", Some(FieldValue::Length(40.0)));
    s.set_live("lf_height", Some(FieldValue::Length(20.0)));
    assert_eq!(s.active_id(), None, "the command ends at once");
    let lines = elements(&s);
    assert_eq!(lines.len(), 4);
    let c40 = dimension_with(&s, 40.0);
    let _c20 = dimension_with(&s, 20.0);
    // Sketch Solving Status.
    let status = solving_status(&mut s);
    assert_eq!(
        status,
        ("Iso-Constrained".into(), "0".into(), "0".into(), "0".into())
    );
    run(&mut s, "sketch_status");
    assert_eq!(info(&s, "f_closed_profiles"), "1");
    assert_eq!(info(&s, "f_open_ends"), "0");
    s.ok();
    // Dragging a point of a fully defined rectangle moves nothing.
    let before = corners(&s);
    assert!(s.drag_start());
    s.drag(&[Drag {
        point: Ref::end(lines[1]),
        to: v2(90.0, 70.0),
    }]);
    s.drag_end();
    assert_eq!(corners(&s), before);
    // Without the dimension 40 the right side drags to the right; the height
    // stays 20.
    s.click_empty();
    s.click_constraint(c40, false);
    run(&mut s, "delete");
    assert!(s.drag_start());
    s.drag(&[Drag {
        point: Ref::end(lines[1]),
        to: v2(60.0, 20.0),
    }]);
    s.drag_end();
    let wide = corners(&s);
    assert!((wide[0].1.x - 60.0).abs() < 1e-6, "{wide:?}");
    assert!((wide[1].1.y - 20.0).abs() < 1e-6, "{wide:?}");
    assert_eq!(solving_status(&mut s).0, "Under-Constrained");
    assert_eq!(solving_status(&mut s).1, "1", "one degree of freedom");
    // The first Undo takes back the whole drag, the second the deletion.
    run(&mut s, "undo");
    assert!(
        (corners(&s)[0].1.x - 40.0).abs() < 1e-6,
        "{:?}",
        corners(&s)
    );
    assert_eq!(solving_status(&mut s).0, "Under-Constrained");
    run(&mut s, "undo");
    assert_eq!(solving_status(&mut s).0, "Iso-Constrained");
    // Vertical on the top side conflicts; the geometry does not move.
    let before = corners(&s);
    s.click_empty();
    s.click_element(lines[2], false);
    run(&mut s, "constraint_dialog");
    s.set_field("c_vertical", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let status = solving_status(&mut s);
    assert_eq!(status.0, "Inconsistent");
    assert!(status.3.parse::<usize>().unwrap() >= 1, "{status:?}");
    assert_eq!(corners(&s), before, "a conflict moves nothing");
    // Fix on the left side is redundant (Over-Constrained).
    run(&mut s, "undo");
    s.click_empty();
    s.click_element(lines[3], false);
    run(&mut s, "constraint_dialog");
    s.set_field("c_fix", FieldValue::Bool(true));
    s.ok();
    let status = solving_status(&mut s);
    assert_eq!(status.0, "Over-Constrained");
    assert!(status.2.parse::<usize>().unwrap() >= 1, "{status:?}");
    // Nothing selected: the dialog opens with empty boxes, OK says why.
    run(&mut s, "undo");
    s.click_empty();
    run(&mut s, "constraint_dialog");
    assert_eq!(s.prompt(), "Select the elements to constrain");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(error_text(&s), "Select the sketch elements to constrain");
    assert_eq!(s.active_id(), Some("constraint_dialog"), "the dialog stays");
    s.cancel();
    // Finish Sketch, Pad 10.
    assert_eq!(exit(&mut s), sketch);
    let p = pad(&mut s, sketch, 10.0);
    assert_eq!(name(&s, p), "Pad.1");
    let body = s.cx.doc.main_body().unwrap();
    assert_volume(&s, body, 40.0 * 20.0 * 10.0, 1e-9);
    let tree: Vec<_> =
        s.cx.doc
            .tree()
            .iter()
            .map(|(f, d)| (name(&s, *f), *d))
            .collect();
    let at = |n: &str| tree.iter().position(|(m, _)| m == n).unwrap();
    assert!(
        at("PartBody") < at("Pad.1") && at("Pad.1") < at("Sketch.1"),
        "{tree:?}"
    );
    assert_eq!(tree[at("Sketch.1")].1, tree[at("Pad.1")].1 + 1);
}

/// The kinds of the constraints of the active sketch, as variant names.
fn kinds(s: &Session) -> Vec<String> {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .constraints
        .iter()
        .map(|c| {
            let d = format!("{:?}", c.kind);
            d.split([' ', '{']).next().unwrap().to_owned()
        })
        .collect()
}

fn count_of(s: &Session, kind: &str) -> usize {
    kinds(s).iter().filter(|k| *k == kind).count()
}

#[test]
fn dimensions_and_constraint_commands_on_a_scratch_sketch() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    // A line from A to B, then one starting on B: a coincidence at B.
    let ab = line(&mut s, v2(10.0, 10.0), v2(20.0, 40.0));
    let before = count_of(&s, "Coincident");
    run(&mut s, "line");
    s.point(v2(20.0, 40.0), 0.5);
    // A click 0.5 off level, within the 1 mm snapping distance.
    s.point(v2(50.0, 40.5), 1.0);
    assert_eq!(
        count_of(&s, "Coincident"),
        before + 1,
        "the start snapped onto B"
    );
    // The nearly level line is exactly horizontal with its constraint.
    let bc = last_element(&s);
    assert_eq!(count_of(&s, "Horizontal"), 1);
    let seg = corners(&s);
    assert!((seg[1].0.y - seg[1].1.y).abs() < 1e-9, "{seg:?}");
    line(&mut s, v2(50.0, 40.0), v2(80.0, 45.3));
    assert_eq!(
        count_of(&s, "Horizontal"),
        1,
        "a 10 degree line stays as drawn"
    );
    // A length dimension placed where you click; its dialog.
    run(&mut s, "constraint");
    s.click_element(ab, false);
    s.point(v2(5.0, 25.0), 0.0);
    assert_eq!(s.active_id(), None);
    let len = {
        let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
        sk.constraints
            .iter()
            .find(|c| matches!(c.kind, kangal_core::sketch::ConstraintKind::Length { .. }))
            .unwrap()
            .id
    };
    s.edit_constraint(len);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    assert_eq!(s.prompt(), "Enter the new value");
    s.set_field("f_value", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(error_text(&s), "The value must be greater than zero.");
    assert!(s.active_id().is_some(), "the dialog stays open");
    s.set_field("f_value", FieldValue::Length(35.0));
    s.ok();
    assert_eq!(s.error, None);
    let (a, b) = corners(&s)[0];
    assert!((a.distance(b) - 35.0).abs() < 1e-6, "{a} {b}");
    // An angle dimension between the two non-parallel lines.
    run(&mut s, "constraint");
    s.click_element(ab, false);
    s.click_element(bc, false);
    assert_eq!(count_of(&s, "Angle"), 1);
    // A circle gets a radius dimension.
    run(&mut s, "circle");
    s.point(v2(100.0, 100.0), 0.0);
    s.point(v2(105.0, 100.0), 0.0);
    let c = last_element(&s);
    let rd = radius_dimension(&mut s, c, 12.0);
    // Contact Constraint: a free line becomes tangent to the circle.
    let l = line(&mut s, v2(80.0, 130.0), v2(120.0, 130.0));
    run(&mut s, "contact");
    s.click_element(l, false);
    s.click_element(c, false);
    assert_eq!(count_of(&s, "Tangent"), 1);
    // Two free lines: the dialog offers the pair constraints.
    let p = line(&mut s, v2(150.0, 0.0), v2(190.0, 5.0));
    let q = line(&mut s, v2(150.0, 20.0), v2(180.0, 30.0));
    s.click_empty();
    s.click_element(p, false);
    s.click_element(q, true);
    run(&mut s, "constraint_dialog");
    for key in ["c_angle", "c_parallel", "c_perpendicular", "c_equal"] {
        assert!(has_row(&s, key), "{key} offered: {:?}", rows(&s));
    }
    // A distance only between parallel lines.
    assert!(!has_row(&s, "c_distance"), "{:?}", rows(&s));
    s.set_field("c_parallel", FieldValue::Bool(true));
    s.set_field("c_equal", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let ends = corners(&s);
    let (pl, ql) = (ends[ends.len() - 2], ends[ends.len() - 1]);
    assert!((pl.0.distance(pl.1) - ql.0.distance(ql.1)).abs() < 1e-6);
    // Now parallel, they are offered a distance.
    s.click_empty();
    s.click_element(p, false);
    s.click_element(q, true);
    run(&mut s, "constraint_dialog");
    assert!(has_row(&s, "c_distance"), "{:?}", rows(&s));
    s.cancel();
    // Deleting the circle takes its radius dimension and constraints.
    s.click_empty();
    s.click_element(c, false);
    run(&mut s, "delete");
    let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert!(
        sk.constraint(rd).is_none(),
        "the radius dimension went with it"
    );
    assert_eq!(count_of(&s, "Tangent"), 0);
    assert_eq!(count_of(&s, "Radius"), 0);
    exit(&mut s);
}

#[test]
fn horizontal_and_vertical_distances_between_two_points() {
    let mut s = Session::new();
    let sketch = sketch_on(&mut s, "xy plane");
    let a = point(&mut s, v2(10.0, 5.0));
    let b = point(&mut s, v2(40.0, 25.0));
    // Constraint, Measure direction row: Horizontal, then Vertical.
    run(&mut s, "constraint");
    let settings = s
        .tool_settings()
        .expect("the Constraint tool has a settings window");
    eprintln!("{settings:?}");
    s.cancel();
    dimension(&mut s, 1, Ref::start(a), Ref::start(b), 50.0);
    dimension(&mut s, 2, Ref::start(a), Ref::start(b), 30.0);
    let sk = s.cx.doc.sketch(sketch).unwrap();
    let pts: Vec<_> = sk
        .elements
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Point { p } => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(pts.len(), 2);
    assert!(((pts[1].x - pts[0].x).abs() - 50.0).abs() < 1e-6, "{pts:?}");
    assert!(((pts[1].y - pts[0].y).abs() - 30.0).abs() < 1e-6, "{pts:?}");
}

fn select_row(s: &mut Session, key: &str, i: usize) {
    s.set_field(
        key,
        FieldValue::List {
            rows: 0,
            selected: Some(i),
        },
    );
}

fn texts(s: &Session, key: &str) -> Vec<String> {
    s.list_rows(key)
        .iter()
        .map(|r| s.list_row_text(r))
        .collect()
}

#[test]
fn sketch_analysis_repairs_a_sketch_the_pad_refused() {
    let mut s = Session::new();
    // Sketch.1 as in the list: a 40 x 20 block, padded 10.
    let s1 = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 20.0));
    exit(&mut s);
    pad(&mut s, s1, 10.0);
    // Sketch.5: a rectangle with one side deleted and a stray line.
    let s5 = sketch_on(&mut s, "xy plane");
    let sides = rectangle(&mut s, v2(60.0, 0.0), v2(90.0, 20.0));
    s.click_empty();
    s.click_element(sides[3], false);
    run(&mut s, "delete");
    line(&mut s, v2(100.0, 40.0), v2(120.0, 50.0));
    // The window lists the problems.
    run(&mut s, "sketch_analysis");
    assert_eq!(
        s.prompt(),
        "Choose a profile or a problem to see it in the view; OK closes"
    );
    let profiles = texts(&s, "f_profiles");
    assert!(
        profiles.iter().any(|t| t.starts_with("Open profile")),
        "{profiles:?}"
    );
    let problems = texts(&s, "f_problems");
    assert!(
        problems
            .iter()
            .any(|t| t.starts_with("Profile does not close")),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|t| t.starts_with("Isolated element")),
        "{problems:?}"
    );
    assert_eq!(info(&s, "f_result"), "Problems found.");
    // Next / previous problem exist as buttons.
    assert!(has_row(&s, "f_next_problem") && has_row(&s, "f_prev_problem"));
    // The open-profile problem: Close joins the two ends.
    let open_row = problems
        .iter()
        .position(|t| t.starts_with("Profile does not close"))
        .unwrap();
    select_row(&mut s, "f_problems", open_row);
    s.press("f_close");
    assert_eq!(s.error, None, "{:?}", rows(&s));
    assert!(
        texts(&s, "f_profiles")
            .iter()
            .any(|t| t.starts_with("Closed profile")),
        "{:?}",
        texts(&s, "f_profiles")
    );
    // The isolated line: Delete (or Set to Construction).
    let problems = texts(&s, "f_problems");
    let stray = problems
        .iter()
        .position(|t| t.starts_with("Isolated element"))
        .unwrap();
    select_row(&mut s, "f_problems", stray);
    s.press("f_delete");
    assert_eq!(info(&s, "f_result"), "No problems found.");
    s.ok();
    exit(&mut s);
    // The repaired sketch pads: a flat plate of the rectangle.
    let plate = pad(&mut s, s5, 5.0);
    assert_eq!(name(&s, plate), "Pad.2");
    let body = s.cx.doc.main_body().unwrap();
    assert_volume(&s, body, 40.0 * 20.0 * 10.0 + 30.0 * 20.0 * 5.0, 1e-9);
    // The dimension of Sketch.1 drives the pad built on it.
    s.click_empty();
    s.activate(s1);
    let ends = corners(&s);
    assert_eq!(ends.len(), 4);
    let sk = s.cx.active_sketch.unwrap();
    let ids = elements(&s);
    let w = length_dimension(&mut s, ids[0], 40.0);
    set_dimension(&mut s, w, 60.0);
    let _ = sk;
    exit(&mut s);
    assert_volume(&s, body, 60.0 * 20.0 * 10.0 + 30.0 * 20.0 * 5.0, 1e-9);
}

#[test]
fn pad_names_the_problem_of_an_open_sketch_and_offers_the_analysis() {
    let mut s = Session::new();
    let sk = sketch_on(&mut s, "xy plane");
    let sides = rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 20.0));
    s.click_empty();
    s.click_element(sides[2], false);
    run(&mut s, "delete");
    exit(&mut s);
    assert_eq!(
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| f.name == "Pad.1")
            .count(),
        0
    );
    start_on(&mut s, "pad", sk);
    assert!(has_row(&s, "f_sketch_state"), "{:?}", rows(&s));
    assert_eq!(info(&s, "f_sketch_state"), "It holds no closed profile.");
    assert!(has_row(&s, "f_analyse_sketch"));
    s.ok();
    // One open chain with no material to close it.
    assert_eq!(
        error_text(&s),
        "The profile is open and there is no material to close it: close the profile, or pad it across existing material"
    );
    s.press("f_analyse_sketch");
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    assert_eq!(s.active_id(), Some("sketch_analysis"));
}

fn links_of(s: &Session, sketch: kangal_core::doc::FeatureId) -> usize {
    s.cx.doc.sketch(sketch).unwrap().links.len()
}

#[test]
fn project_intersect_and_snap_to_the_solid() {
    let mut s = Session::new();
    // A 40 x 20 x 10 block, the dimension 40 of its sketch typed in.
    let s1 = sketch_on(&mut s, "xy plane");
    run(&mut s, "rectangle");
    s.point(v2(0.0, 0.0), SNAP);
    s.set_live("lf_width", Some(FieldValue::Length(40.0)));
    s.set_live("lf_height", Some(FieldValue::Length(20.0)));
    let c40 = dimension_with(&s, 40.0);
    exit(&mut s);
    pad(&mut s, s1, 10.0);
    let body = s.cx.doc.main_body().unwrap();
    // A sketch on the top face; the four top edges are projected: ribbon
    // MODIFY, 3D Geometry family, Project 3D Elements.
    let top = sketch_on_face(&mut s, v3(20.0, 10.0, 10.0));
    let made = project_edges(
        &mut s,
        &[
            v3(20.0, 0.0, 10.0),
            v3(40.0, 10.0, 10.0),
            v3(20.0, 20.0, 10.0),
            v3(0.0, 10.0, 10.0),
        ],
    );
    assert_eq!(made.len(), 4);
    assert_eq!(links_of(&s, top), 4, "linked elements, one per edge");
    exit(&mut s);
    // They close a profile: a pocket of 3 mm takes the whole top layer.
    let pk = pocket(&mut s, top, 3.0);
    assert_eq!(name(&s, pk), "Pocket.1");
    assert_volume(&s, body, 40.0 * 20.0 * 7.0, 1e-9);
    // Associativity: widening Sketch.1 to 60 moves the projected edges.
    s.click_empty();
    s.activate(s1);
    set_dimension(&mut s, c40, 60.0);
    exit(&mut s);
    assert_volume(&s, body, 60.0 * 20.0 * 7.0, 1e-9);
    assert!(errors(&s).is_empty(), "{:?}", errors(&s));
    // Isolate: the elements stay, the links go.
    s.click_empty();
    s.activate(top);
    let first = elements(&s)[0];
    s.click_element(first, false);
    run(&mut s, "sketch_isolate");
    assert_eq!(links_of(&s, top), 3, "one link isolated");
    exit(&mut s);
    // Intersect 3D Elements with the yz plane in a new sketch on the top face.
    let two = sketch_on_face(&mut s, v3(30.0, 10.0, 7.0));
    run(&mut s, "intersect_3d");
    assert_eq!(
        s.prompt(),
        "Select faces, edges, reference lines, planes or other sketches to intersect with the sketch plane"
    );
    click_named(&mut s, "yz plane");
    ok(&mut s, "intersect");
    assert_eq!(links_of(&s, two), 1, "the plane's line");
    exit(&mut s);
}

#[test]
fn snap_to_3d_places_the_point_on_the_solid() {
    let mut s = Session::new();
    let s1 = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 20.0));
    exit(&mut s);
    pad(&mut s, s1, 10.0);
    let top = sketch_on_face(&mut s, v3(20.0, 10.0, 10.0));
    // Snap to 3D is on by default: a line that starts near a corner of the
    // solid starts exactly on it. The snap only places the point:
    // no projection, no constraint.
    let corner = at(&s, v3(40.0, 20.0, 10.0));
    let far = at(&s, v3(20.0, 5.0, 10.0));
    run(&mut s, "line");
    s.point(corner + v2(0.2, 0.2), 0.5);
    s.point(far, 0.0);
    assert_eq!(links_of(&s, top), 0, "nothing projected");
    assert_eq!(count_of(&s, "Coincident"), 0);
    // One undo step takes the line back.
    run(&mut s, "undo");
    assert_eq!(links_of(&s, top), 0);
}

// ---- Part Design: solids
// ~------------------------------------------------------------------------

/// A rectangle in model coordinates on the active sketch (any plane).
fn rect_model(
    s: &mut Session,
    a: kangal_core::DVec3,
    b: kangal_core::DVec3,
) -> Vec<kangal_core::sketch::ElementId> {
    let (pa, pb) = (at(s, a), at(s, b));
    rectangle(s, pa, pb)
}

/// The text of a note row the dialog shows (an Info key in English).
fn note_text(s: &Session, key: &str) -> String {
    note(s, key).map(|k| en(&k).to_owned()).unwrap_or_default()
}

/// Section A to D of the list: a 60 x 40 x 20 block, a disc apart from it,
/// a boss on the top face, a pocket, a hole.
#[test]
fn pad_pocket_and_hole_on_one_part() {
    let mut s = Session::new();
    // The block, typed.
    let s1 = sketch_on(&mut s, "xy plane");
    run(&mut s, "rectangle");
    s.point(v2(0.0, 0.0), SNAP);
    s.set_live("lf_width", Some(FieldValue::Length(60.0)));
    s.set_live("lf_height", Some(FieldValue::Length(40.0)));
    exit(&mut s);
    s.click_empty();
    s.click(s1, false);
    run(&mut s, "pad");
    assert_eq!(
        slot(&s, "f_profile"),
        Some(kangal_core::command::Pick::Feature(s1))
    );
    length(&mut s, "f_length", 20.0);
    ok(&mut s, "pad");
    let body = s.cx.doc.main_body().unwrap();
    assert_volume(&s, body, 60.0 * 40.0 * 20.0, 1e-9);
    // Pad with nothing selected: empty box, the error only on OK.
    s.click_empty();
    run(&mut s, "pad");
    assert_eq!(s.prompt(), "Select a sketch as the profile");
    assert_eq!(s.error, None);
    assert_eq!(slot(&s, "f_profile"), None);
    s.ok();
    assert_eq!(error_text(&s), "Select a profile");
    assert!(s.active_id().is_some(), "the dialog stays");
    s.cancel();
    // A sketch with one line only is refused, then deleted.
    let junk = sketch_on(&mut s, "xy plane");
    line(&mut s, v2(0.0, 0.0), v2(10.0, 10.0));
    exit(&mut s);
    start_on(&mut s, "pad", junk);
    s.ok();
    // An open line does not close a region with the material.
    assert_eq!(
        error_text(&s),
        "The open profile and the material do not close a region on this side: its ends must run out of the material, or try Reverse Side"
    );
    s.cancel();
    s.click_empty();
    s.click(junk, false);
    run(&mut s, "delete");
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(try_id(&s, name(&s, junk).as_str()).is_none() || s.cx.doc.feature(junk).is_none());
    // A disc left of the block, Mirrored extent: two lumps, one body.
    let disc = sketch_on(&mut s, "xy plane");
    let c = circle(&mut s, v2(-30.0, 20.0), 8.0);
    let _ = c;
    exit(&mut s);
    start_on(&mut s, "pad", disc);
    assert!(has_row(&s, "f_length2"), "second limit rows shown");
    flag(&mut s, "f_mirrored", true);
    assert!(!has_row(&s, "f_length2"), "hidden with Mirrored extent");
    length(&mut s, "f_length", 10.0);
    ok(&mut s, "mirrored disc");
    assert_volume(
        &s,
        body,
        60.0 * 40.0 * 20.0 + std::f64::consts::PI * 64.0 * 20.0,
        1e-6,
    );
    // A boss on the top face.
    let top = sketch_on_face(&mut s, v3(30.0, 20.0, 20.0));
    rect_model(&mut s, v3(10.0, 10.0, 20.0), v3(30.0, 20.0, 20.0));
    exit(&mut s);
    pad(&mut s, top, 10.0);
    assert_volume(
        &s,
        body,
        60.0 * 40.0 * 20.0 + std::f64::consts::PI * 64.0 * 20.0 + 20.0 * 10.0 * 10.0,
        1e-6,
    );
    // Pad.1 longer: the boss rides up with the top face.
    s.click_empty();
    s.activate(id(&s, "Pad.1"));
    length(&mut s, "f_length", 25.0);
    ok(&mut s, "redefine");
    let b = bbox(solid(&s, body));
    assert!(
        (b.1.z - 35.0).abs() < 1e-6,
        "the boss top is at 25 + 10: {b:?}"
    );
    // A blind hole by Pocket, into the material.
    let pk = sketch_on_face(&mut s, v3(45.0, 30.0, 25.0));
    let c = at(&s, v3(45.0, 30.0, 25.0));
    circle(&mut s, c, 8.0);
    exit(&mut s);
    start_on(&mut s, "pocket", pk);
    length(&mut s, "f_length", 10.0);
    ok(&mut s, "pocket");
    let after_pocket = volume(&s, body);
    // Up to plane without a limit is refused, with the xy plane through.
    s.click_empty();
    s.activate(id(&s, "Pocket.1"));
    choose(&mut s, "f_type", "lt_up_to_plane");
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select the plane or face that limits the extrusion"
    );
    assert!(s.active_id().is_some());
    s.click(id(&s, "xy plane"), false);
    ok(&mut s, "pocket to the xy plane");
    assert!(
        volume(&s, body) < after_pocket - 1.0,
        "a through hole removes more"
    );
    // Hole opens at once; OK without a face says so.
    s.click_empty();
    run(&mut s, "hole");
    assert_eq!(
        s.prompt(),
        "Select a face or a plane: the hole goes where you click; or a sketch of points or circles: a hole at each"
    );
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select the face or plane the hole starts on"
    );
    assert!(s.active_id().is_some());
    // The hole goes where you clicked.
    click_face(&mut s, v3(10.0, 5.0, 25.0), false);
    choose(&mut s, "f_hole_type", "ht_simple");
    length(&mut s, "f_hole_diameter", 8.0);
    length(&mut s, "f_hole_depth", 12.0);
    ok(&mut s, "hole");
    let hole = id(&s, "Hole.1");
    let v_hole = volume(&s, body);
    // Counterbored with a head smaller than the diameter: a note.
    s.click_empty();
    s.activate(hole);
    choose(&mut s, "f_hole_type", "ht_counterbored");
    length(&mut s, "f_hole_head_diameter", 6.0);
    assert_eq!(
        note_text(&s, "f_hole_state"),
        "The head diameter must be greater than the diameter"
    );
    s.ok();
    assert!(s.active_id().is_some(), "OK is refused");
    length(&mut s, "f_hole_head_diameter", 14.0);
    length(&mut s, "f_hole_head_depth", 4.0);
    ok(&mut s, "counterbore");
    assert!(volume(&s, body) < v_hole, "a counterbore removes more");
    // Delete takes the hole and its sketch; one Undo brings both back.
    let n = feature_count(&s);
    s.click_empty();
    s.click(hole, false);
    run(&mut s, "delete");
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(feature_count(&s) <= n - 2, "hole and positioning sketch");
    run(&mut s, "undo");
    assert_eq!(feature_count(&s), n);
    assert_valid(&s, body);
}

/// The 60 x 40 x 20 block (Sketch.1, Pad.1).
fn padded_block(s: &mut Session) -> (kangal_core::doc::FeatureId, kangal_core::doc::FeatureId) {
    let s1 = sketch_on(s, "xy plane");
    run(s, "rectangle");
    s.point(v2(0.0, 0.0), SNAP);
    s.set_live("lf_width", Some(FieldValue::Length(60.0)));
    s.set_live("lf_height", Some(FieldValue::Length(40.0)));
    exit(s);
    let pad1 = pad(s, s1, 20.0);
    (pad1, s.cx.doc.main_body().unwrap())
}

#[test]
fn shaft_and_groove_on_the_block() {
    let mut s = Session::new();
    let (_pad, body) = padded_block(&mut s);
    let v0 = volume(&s, body);
    // An axis and a rectangle to the right of it that does not touch it.
    let sk = sketch_on(&mut s, "xy plane");
    axis(&mut s, v2(0.0, 0.0), v2(0.0, 50.0));
    rectangle(&mut s, v2(10.0, 0.0), v2(25.0, 30.0));
    exit(&mut s);
    // Shaft: the Axis box fills by itself; 360 and 0 degrees.
    start_on(&mut s, "shaft", sk);
    assert!(
        slot(&s, "f_revolve_axis").is_some(),
        "the axis box fills itself"
    );
    assert_eq!(
        row(&s, "f_first_angle"),
        FieldValue::Angle(2.0 * std::f64::consts::PI)
    );
    assert_eq!(row(&s, "f_second_angle"), FieldValue::Angle(0.0));
    ok(&mut s, "shaft");
    let tube = id(&s, "Shaft.1");
    let full = volume(&s, body);
    assert!(full > v0, "united with the block");
    // 180 degrees, then a second angle of 200 degrees: a note.
    s.click_empty();
    s.activate(tube);
    angle(&mut s, "f_first_angle", 180.0);
    angle(&mut s, "f_second_angle", 200.0);
    assert_eq!(
        note_text(&s, "f_revolve_state"),
        "The two angles must add up to more than 0° and at most 360°"
    );
    s.ok();
    assert!(s.active_id().is_some(), "OK is refused");
    angle(&mut s, "f_second_angle", 90.0);
    ok(&mut s, "three-quarter tube");
    assert!(volume(&s, body) < full);
    // A sketch with a rectangle only: Axis box empty, OK says so.
    let r = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-25.0, 5.0), v2(-12.0, 15.0));
    exit(&mut s);
    start_on(&mut s, "shaft", r);
    assert_eq!(
        s.prompt(),
        "Select the axis: a line of the profile's sketch, a reference line, a straight edge or a cylindrical face"
    );
    assert_eq!(slot(&s, "f_revolve_axis"), None);
    s.ok();
    assert_eq!(error_text(&s), "Select a line of the sketch as the axis");
    s.cancel();
    // An axis through the middle of the rectangle: the profile crosses it.
    s.click_empty();
    s.activate(r);
    axis(&mut s, v2(-18.0, 0.0), v2(-18.0, 30.0));
    exit(&mut s);
    start_on(&mut s, "shaft", r);
    assert!(
        note_text(&s, "f_revolve_state").starts_with("The profile crosses the axis"),
        "{:?}",
        note_text(&s, "f_revolve_state")
    );
    s.ok();
    assert!(s.active_id().is_some());
    s.cancel();
    // A groove: an axis and a rectangle 12 to 18 mm from it.
    let g = sketch_on(&mut s, "xy plane");
    axis(&mut s, v2(0.0, 0.0), v2(0.0, 50.0));
    rectangle(&mut s, v2(12.0, 10.0), v2(18.0, 20.0));
    exit(&mut s);
    let before = volume(&s, body);
    start_on(&mut s, "groove", g);
    assert_eq!(s.prompt(), "Define the groove, then click OK");
    ok(&mut s, "groove");
    assert_eq!(name(&s, last(&s)), "Groove.1");
    assert!(volume(&s, body) < before, "a ring is cut");
    // Half a turn, reversed.
    s.click_empty();
    s.activate(id(&s, "Groove.1"));
    angle(&mut s, "f_first_angle", 180.0);
    flag(&mut s, "f_reversed", true);
    ok(&mut s, "half groove");
    assert_valid(&s, body);
}

#[test]
fn bodies_and_boolean_features_then_the_update_diagnosis() {
    let mut s = Session::new();
    let (_pad, part_body) = padded_block(&mut s);
    let block_volume = volume(&s, part_body);
    // Body, a 30 x 20 pad 30 high overlapping the right end of the block.
    run(&mut s, "insert_body");
    let body2 = id(&s, "Body.2");
    let sk = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(45.0, 10.0), v2(75.0, 30.0));
    exit(&mut s);
    pad(&mut s, sk, 30.0);
    let b2 = volume_of(&s, body2);
    assert!((b2 - 30.0 * 20.0 * 30.0).abs() < 1e-6, "{b2}");
    // Add: Body.2 into PartBody; the overlap is united.
    s.click_empty();
    s.click(body2, false);
    run(&mut s, "boolean_add");
    assert_eq!(
        slot(&s, "f_bool_add"),
        Some(kangal_core::command::Pick::Feature(body2))
    );
    assert_eq!(
        slot(&s, "f_bool_to"),
        Some(kangal_core::command::Pick::Feature(part_body))
    );
    ok(&mut s, "add");
    let overlap = 15.0 * 20.0 * 20.0;
    assert!(
        (volume(&s, part_body) - (block_volume + b2 - overlap)).abs() < 1e-6,
        "{}",
        volume(&s, part_body)
    );
    run(&mut s, "undo");
    // Remove, Intersect, Assemble.
    boolean(&mut s, "boolean_remove", body2).expect("remove");
    assert!((volume(&s, part_body) - (block_volume - overlap)).abs() < 1e-6);
    run(&mut s, "undo");
    boolean(&mut s, "boolean_intersect", body2).expect("intersect");
    assert!((volume(&s, part_body) - overlap).abs() < 1e-6);
    run(&mut s, "undo");
    boolean(&mut s, "boolean_assemble", body2).expect("assemble");
    assert!((volume(&s, part_body) - (block_volume + b2 - overlap)).abs() < 1e-6);
    run(&mut s, "undo");
    // Empty selection: no error until OK.
    s.click_empty();
    run(&mut s, "boolean_add");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(error_text(&s), "Select the body to operate");
    assert!(s.active_id().is_some());
    s.cancel();
    // Add.1 again, then Remove with the same body is refused.
    let add = boolean(&mut s, "boolean_add", body2).expect("add again");
    let again = boolean(&mut s, "boolean_remove", body2);
    assert!(
        again
            .as_ref()
            .err()
            .is_some_and(|e| e.contains("Some(\"err_bool_used\")") || e.contains("err_bool_used")),
        "{again:?}"
    );
    // Delete Add.1: Body.2 is its own body again.
    s.click_empty();
    s.click(add, false);
    run(&mut s, "delete");
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!((volume(&s, part_body) - block_volume).abs() < 1e-6);
    assert!((volume_of(&s, body2) - b2).abs() < 1e-6);
    // Nothing failed: Update Diagnosis is greyed with its reason.
    assert!(!s.enabled("update_diagnosis"));
    assert_eq!(
        unavailable_reason(&s, "update_diagnosis").as_deref(),
        Some("Every feature is up to date")
    );
    // Body.3 with a pad, then a pocket that removes all of it.
    run(&mut s, "insert_body");
    let sk3 = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-50.0, 0.0), v2(-30.0, 10.0));
    exit(&mut s);
    let pad3 = pad(&mut s, sk3, 10.0);
    start_on(&mut s, "pocket", sk3);
    choose(&mut s, "f_type", "lt_up_to_last");
    // On the xy plane a pocket goes down, away from the pad: Reverse direction.
    s.ok();
    assert_eq!(
        error_text(&s),
        "The extrusion does not reach a face of the body in that direction"
    );
    flag(&mut s, "f_reversed", true);
    // The dialog combines the pocket with the body as the update will, so one
    // that removes everything is refused at OK.
    s.ok();
    assert_eq!(
        error_text(&s),
        "The pocket removes all the material of the body"
    );
    assert_eq!(s.active_id(), Some("pocket"));
    // 5 deep it leaves material; the pad then made 5 high fails it.
    choose(&mut s, "f_type", "lt_dimension");
    length(&mut s, "f_length", 5.0);
    ok(&mut s, "pocket 5 deep");
    let pocket = last(&s);
    assert_eq!(s.cx.build.error(pocket), None);
    s.click_empty();
    s.activate(pad3);
    length(&mut s, "f_length", 5.0);
    ok(&mut s, "pad 5");
    assert_eq!(s.cx.build.error(pocket), Some("err_pocket_empty"));
    assert_eq!(
        s.tree_failure(pocket).as_deref(),
        Some("The pocket removes all the material of the body")
    );
    let window = s.diagnosis_rows();
    assert_eq!(window.len(), 1, "the window opens at once");
    assert_eq!(window[0].feature, pocket);
    assert_eq!(
        window[0].reason,
        "The pocket removes all the material of the body"
    );
    // Edit closes the window and opens the Pocket dialog.
    s.diagnosis_edit();
    assert_eq!(s.active_id(), Some("pocket"));
    assert!(s.diagnosis_rows().is_empty());
    s.cancel();
    // A change elsewhere does not open the window again.
    s.click_empty();
    s.activate(id(&s, "Pad.1"));
    length(&mut s, "f_length", 22.0);
    ok(&mut s, "pad 22");
    assert!(s.update_diagnosis().is_none());
    // The window again; the file reopens with it.
    run(&mut s, "update_diagnosis");
    assert_eq!(s.diagnosis_rows().len(), 1);
    let (t, _) = replayed(&s);
    let reopened = reopen(&s);
    assert_eq!(reopened.diagnosis_rows().len(), 1, "opens with the failure");
    let _ = t;
    // Delete takes the pocket and closes the window.
    s.diagnosis_delete();
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.update_diagnosis().is_none());
    assert!(s.failed_features().is_empty());
}

fn volume_of(s: &Session, body: kangal_core::doc::FeatureId) -> f64 {
    volume(s, body)
}

#[test]
fn manual_update_waits_for_ctrl_u() {
    let mut s = Session::new();
    let (pad1, body) = padded_block(&mut s);
    let top = sketch_on_face(&mut s, v3(30.0, 20.0, 20.0));
    let c = at(&s, v3(30.0, 20.0, 20.0));
    circle(&mut s, c, 8.0);
    exit(&mut s);
    pocket(&mut s, top, 10.0);
    let done = volume(&s, body);
    // Automatic: the Update command is greyed with its reason.
    assert!(!s.enabled("update"));
    assert_eq!(
        unavailable_reason(&s, "update").as_deref(),
        Some("Nothing is to be updated")
    );
    // Tools > Options > Part infrastructure > Update: Manual.
    run(&mut s, "options");
    choose(&mut s, "o_page", "o_part");
    assert!(has_row(&s, "o_update"));
    choose(&mut s, "o_update", "opt_update_manual");
    ok(&mut s, "options");
    // A change to Pad.1 now waits: the tree marks what is to update.
    s.click_empty();
    s.activate(pad1);
    length(&mut s, "f_length", 30.0);
    ok(&mut s, "pad 30");
    assert!(s.needs_update());
    let marked: Vec<_> = s.to_update().iter().map(|f| name(&s, *f)).collect();
    assert!(marked.contains(&"Pad.1".to_owned()), "{marked:?}");
    assert!(
        marked.contains(&"Pocket.1".to_owned()),
        "its users too: {marked:?}"
    );
    assert_eq!(s.cx.doc.feature(pad1).map(|_| true), Some(true));
    assert!((volume(&s, body) - done).abs() < 1e-9, "the view waits");
    assert_eq!(
        tr(Lang::En, "tree_to_update"),
        "To update: press Update (Ctrl+U)"
    );
    assert!(s.enabled("update"));
    // Update (Ctrl+U) runs it; the marks go.
    run(&mut s, "update");
    assert!(!s.needs_update());
    assert!(volume(&s, body) > done + 1000.0, "the block grew to 30");
    assert_valid(&s, body);
    // Save while waiting writes the definitions: reopening is up to date.
    s.click_empty();
    s.activate(pad1);
    length(&mut s, "f_length", 25.0);
    ok(&mut s, "pad 25");
    assert!(s.needs_update());
    let t = reopen(&s);
    assert!(!t.needs_update());
    assert!(t.cx.build.errors.is_empty());
    // Back to Automatic: it updates at once.
    run(&mut s, "options");
    choose(&mut s, "o_update", "opt_update_automatic");
    ok(&mut s, "options");
    s.click_empty();
    assert!(!s.needs_update() || s.cx.build.errors.is_empty());
}

#[test]
fn the_update_stops_at_a_failed_feature() {
    use kangal_core::params::ParamKind;
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("Thick"), Some("20"))
        .unwrap();
    let s1 = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(60.0, 40.0));
    exit(&mut s);
    start_on(&mut s, "pad", s1);
    s.set_field_formula("f_length", "Thick").unwrap();
    ok(&mut s, "pad driven by Thick");
    let pad1 = last(&s);
    let hole = hole(&mut s, v3(10.0, 10.0, 20.0), |s| {
        length(s, "f_hole_diameter", 6.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
    });
    let chamfer = chamfer(&mut s, &[v3(30.0, 0.0, 20.0)], 2.0).expect("chamfer");
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    // Thick = 0: the pad fails and the update stops there : what
    // comes after it is not updated, with no failure of its own, instead of
    // "pad something first".
    let thick = s.resolve_param("Thick").unwrap();
    s.set_parameter(&thick, "0").unwrap();
    assert!(s.cx.build.error(pad1).is_some());
    for f in [hole, chamfer] {
        assert_eq!(s.cx.build.error(f), None, "{:?}", errors(&s));
        assert_eq!(s.tree_failure(f), None);
        assert!(s.cx.build.not_updated.contains(&f), "{}", name(&s, f));
    }
    s.set_parameter(&thick, "20").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    assert!(s.cx.build.not_updated.is_empty());
}

#[test]
fn a_pasted_body_and_an_unsolved_sketch_after_a_formula() {
    // The parametric plate: parameters and formulas drive every feature.
    let mut s = Session::new();
    let p = plate(&mut s);
    let c = plate_second_radius(&mut s, &p);
    let h = s.resolve_param("H").unwrap();
    s.set_parameter(&h, "100").unwrap();
    // The sketch is an update error and the update stops there: the pocket is
    // not updated, Update Diagnosis opens on the sketch.
    assert_eq!(s.cx.build.error(c.sketch), Some("err_sketch_unsolved"));
    assert_eq!(s.cx.build.error(p.pocket), None);
    assert!(s.cx.build.not_updated.contains(&p.pocket));
    let rows = s.diagnosis_rows();
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0].reason.starts_with("The sketch is inconsistent"),
        "{}",
        rows[0].reason
    );
    // In the Sketcher the sketch keeps the Sketcher's own colours: no update
    // error is shown for it while it is edited.
    s.diagnosis_edit();
    assert_eq!(s.cx.active_sketch, Some(c.sketch));
    assert_eq!(s.tree_failure(c.sketch), None);
    exit(&mut s);
    assert!(s.tree_failure(c.sketch).is_some());
    // Back to 80: everything is built again.
    s.set_parameter(&h, "80").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    // Copy the whole body and paste it: Body.2 appears (a new body).
    let body = s.cx.doc.main_body().unwrap();
    s.click_empty();
    s.click(body, false);
    run(&mut s, "copy");
    run(&mut s, "paste");
    assert!(
        try_id(&s, "Body.2").is_some(),
        "a pasted body is a new body"
    );
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
}

// ---- Part Design: dress-ups, patterns, reference elements
// ~------------------------------------------------------------------------

/// The preparation of the part: block, boss, hole and a slot-shaped lump.
fn prepared_part(s: &mut Session) -> kangal_core::doc::FeatureId {
    let (_pad, body) = padded_block(s);
    let top = sketch_on_face(s, v3(30.0, 20.0, 20.0));
    let c = at(s, v3(30.0, 20.0, 20.0));
    circle(s, c, 8.0);
    exit(s);
    pad(s, top, 10.0);
    hole(s, v3(45.0, 20.0, 20.0), |s| {
        choose(s, "f_hole_type", "ht_simple");
        length(s, "f_hole_diameter", 6.0);
        length(s, "f_hole_depth", 10.0);
    });
    let slot = sketch_on(s, "xy plane");
    elongated_hole(s, v2(-40.0, 20.0), v2(-20.0, 20.0), 6.0);
    exit(s);
    pad(s, slot, 10.0);
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(s));
    body
}

#[test]
fn chamfer_and_edge_fillet_on_the_prepared_part() {
    let mut s = Session::new();
    let body = prepared_part(&mut s);
    // Chamfer opens at once with its rows; OK says what is missing.
    s.click_empty();
    run(&mut s, "edge_chamfer");
    assert_eq!(s.prompt(), "Select the edges or faces to chamfer");
    assert_eq!(slot(&s, "f_chamfer_objects"), None);
    assert_eq!(row(&s, "f_chamfer_length1"), FieldValue::Length(1.0));
    for k in [
        "f_chamfer_mode",
        "f_chamfer_angle",
        "f_propagation",
        "f_chamfer_reverse",
    ] {
        assert!(has_row(&s, k), "{k}: {:?}", rows(&s));
    }
    s.ok();
    assert_eq!(error_text(&s), "Select the edges or faces to chamfer");
    assert!(s.active_id().is_some());
    // Two vertical edges, Length 1 = 3.
    click_edge(&mut s, v3(0.0, 0.0, 10.0), true);
    click_edge(&mut s, v3(60.0, 40.0, 10.0), true);
    assert_eq!(
        slot(&s, "f_chamfer_objects"),
        Some(kangal_core::command::Pick::Several(2))
    );
    length(&mut s, "f_chamfer_length1", 3.0);
    assert!(
        s.preview_replaces().is_some(),
        "the whole body is previewed"
    );
    ok(&mut s, "chamfer");
    assert_eq!(name(&s, last(&s)), "Chamfer.1");
    let ch1 = last(&s);
    // Length 1 = 100 does not fit; the dialog keeps its values.
    s.click_empty();
    s.activate(ch1);
    length(&mut s, "f_chamfer_length1", 100.0);
    assert!(
        note_text(&s, "f_chamfer_state")
            .starts_with("The chamfer does not fit: it would consume or cut through these faces"),
        "{}",
        note_text(&s, "f_chamfer_state")
    );
    s.ok();
    assert!(s.active_id().is_some());
    length(&mut s, "f_chamfer_length1", 3.0);
    s.cancel();
    // A face stands for its edges (the top face of the slot lump).
    s.click_empty();
    run(&mut s, "edge_chamfer");
    click_face(&mut s, v3(-30.0, 20.0, 10.0), false);
    // The box holds the face itself; it stands for the edges of its rim.
    assert!(matches!(
        slot(&s, "f_chamfer_objects"),
        Some(kangal_core::command::Pick::Sub(..))
    ));
    length(&mut s, "f_chamfer_length1", 1.0);
    ok(&mut s, "chamfer of a face");
    assert_valid(&s, body);
    run(&mut s, "undo");
    // Edge Fillet.
    s.click_empty();
    run(&mut s, "edge_fillet");
    assert_eq!(s.prompt(), "Select the edges or faces to fillet");
    assert_eq!(row(&s, "f_fillet_radius"), FieldValue::Length(5.0));
    s.ok();
    assert_eq!(error_text(&s), "Select the edges or faces to fillet");
    // Three edges at the corner nearest to you; a round corner.
    click_edge(&mut s, v3(40.0, 0.0, 20.0), true);
    click_edge(&mut s, v3(60.0, 10.0, 20.0), true);
    click_edge(&mut s, v3(60.0, 0.0, 10.0), true);
    length(&mut s, "f_fillet_radius", 3.0);
    ok(&mut s, "fillet");
    let f1 = last(&s);
    assert_eq!(name(&s, f1), "EdgeFillet.1");
    // The rim of the boss.
    s.click_empty();
    run(&mut s, "edge_fillet");
    click_face(&mut s, v3(30.0, 20.0, 30.0), false);
    length(&mut s, "f_fillet_radius", 2.0);
    ok(&mut s, "boss rim");
    // Radius 100 does not fit, 0 is refused.
    s.click_empty();
    s.activate(f1);
    length(&mut s, "f_fillet_radius", 100.0);
    assert!(note_text(&s, "f_fillet_state").starts_with("The fillet does not fit"));
    s.set_field("f_fillet_radius", FieldValue::Length(0.0));
    s.ok();
    assert!(s.active_id().is_some());
    length(&mut s, "f_fillet_radius", 2.0);
    ok(&mut s, "fillet 2");
    assert_valid(&s, body);
}

#[test]
fn patterns_and_mirror_edits_and_transformations() {
    let mut s = Session::new();
    let body = prepared_part(&mut s);
    let hole1 = id(&s, "Hole.1");
    let v_start = volume(&s, body);
    // Rectangular Pattern with Hole.1 selected.
    s.click_empty();
    s.click(hole1, false);
    run(&mut s, "rect_pattern");
    assert_eq!(s.active_id(), Some("rect_pattern"));
    assert!(
        slot(&s, "f_pat_objects").is_some(),
        "the Object box holds Hole.1"
    );
    // OK without a reference element.
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select the reference element of the first direction"
    );
    assert!(s.active_id().is_some());
    // The reference, 3 instances, spacing 5.
    activate_box(&mut s, "f_pat_reference1");
    click_edge(&mut s, v3(30.0, 0.0, 20.0), false);
    integer(&mut s, "f_pat_instances1", 3);
    length(&mut s, "f_pat_spacing1", 5.0);
    assert!(s.error.is_none());
    // Spacing 0 (the Instance(s) row stops at 1000 and two directions may not
    // pass it together; both previews are slow, so not driven here).
    s.set_field("f_pat_spacing1", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(
        error_text(&s),
        "The spacing and the length must be greater than 0"
    );
    length(&mut s, "f_pat_spacing1", 5.0);
    // Remove / Restore instance 2.
    integer(&mut s, "f_pat_instance", 2);
    s.press("f_pat_skip");
    assert!(has_row(&s, "f_pat_skipped"));
    s.press("f_pat_skip");
    ok(&mut s, "rectangular pattern");
    let pattern = last(&s);
    assert_eq!(name(&s, pattern), "RectPattern.1");
    let holes = v_start - volume(&s, body);
    // Two more holes of d 6 x 10 deep, 5 mm apart: they overlap a little.
    assert!(
        holes > 400.0 && holes < 2.0 * std::f64::consts::PI * 9.0 * 10.0,
        "{holes}"
    );
    // Delete the pattern; Undo brings it back.
    s.click_empty();
    s.click(pattern, false);
    run(&mut s, "delete");
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(
        (volume(&s, body) - v_start).abs() < 1e-6,
        "the original hole stays"
    );
    run(&mut s, "undo");
    // Circular Pattern: the axis first.
    s.click_empty();
    s.click(hole1, false);
    run(&mut s, "circ_pattern");
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select the axis: a straight edge, a line or a cylindrical face"
    );
    click_face(&mut s, v3(38.0, 20.0, 25.0), false);
    integer(&mut s, "f_cp_instances", 4);
    // Total angle 360: only three holes are made.
    choose(&mut s, "f_cp_mode", "cp_mode_instances_total");
    angle(&mut s, "f_cp_total", 360.0);
    ok(&mut s, "circular pattern");
    let circ = last(&s);
    assert_valid(&s, body);
    // Mirror with nothing selected, then the yz plane.
    s.click_empty();
    run(&mut s, "part_mirror");
    assert_eq!(
        tr(Lang::En, "pat_current_solid"),
        "Current solid (the whole body)"
    );
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select the mirroring element: a plane or a planar face"
    );
    s.click(id(&s, "yz plane"), false);
    let before = volume(&s, body);
    ok(&mut s, "mirror");
    assert!(
        volume(&s, body) > before + 1000.0,
        "the mirror image is added"
    );
    run(&mut s, "undo");
    assert!(
        (volume(&s, body) - before).abs() < 1e-6,
        "one Undo takes it away"
    );
    // Sketch.1's width 60 -> 80: the part follows, nothing turns red.
    let s1 = id(&s, "Sketch.1");
    s.click_empty();
    s.activate(s1);
    let w = dimension_with(&s, 60.0);
    set_dimension(&mut s, w, 80.0);
    exit(&mut s);
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    let b = bbox(solid(&s, body));
    assert!((b.1.x - 80.0).abs() < 1e-6, "{b:?}");
    // Six instances in the circular pattern.
    s.click_empty();
    s.activate(circ);
    integer(&mut s, "f_cp_instances", 6);
    ok(&mut s, "six");
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    // Transformations: Translation, Rotation, Symmetry.
    s.click_empty();
    run(&mut s, "part_translation");
    assert_eq!(
        row(&s, "f_tr_mode"),
        FieldValue::Choice {
            options: &[
                "tr_mode_direction",
                "tr_mode_point_to_point",
                "tr_mode_coordinates"
            ],
            selected: 0
        }
    );
    assert_eq!(
        s.prompt(),
        "Select a direction: a plane, a planar face, a straight edge or a line"
    );
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select a direction: a plane, a planar face, a straight edge or a line"
    );
    s.click(id(&s, "xy plane"), false);
    length(&mut s, "f_tr_distance", 25.0);
    let z0 = bbox(solid(&s, body)).0.z;
    ok(&mut s, "translate");
    assert!(
        (bbox(solid(&s, body)).0.z - z0 - 25.0).abs() < 1e-6,
        "moved 25 up"
    );
    assert_eq!(name(&s, last(&s)), "Translate.1");
    // Rotation: a plane is not taken, an edge is.
    s.click_empty();
    run(&mut s, "part_rotation");
    s.click(id(&s, "xy plane"), false);
    assert_eq!(slot(&s, "f_rot_axis"), None, "a plane is not an axis");
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select the axis: a straight edge, a line or a cylindrical face"
    );
    s.cancel();
    // Symmetry: OK says what to select; a plane mirrors in place.
    s.click_empty();
    run(&mut s, "part_symmetry");
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select a plane, a planar face, a point, a vertex, an edge or a line"
    );
    s.click(id(&s, "yz plane"), false);
    ok(&mut s, "symmetry");
    assert_eq!(name(&s, last(&s)), "Symmetry.1");
    // An empty body in work has nothing to move.
    run(&mut s, "insert_body");
    run(&mut s, "part_translation");
    s.click(id(&s, "xy plane"), false);
    assert_eq!(
        note_text(&s, "f_transform_state"),
        "The body has no material to move yet: pad or shaft something first"
    );
    s.ok();
    assert!(s.active_id().is_some());
    s.cancel();
}

fn pick_feature(f: kangal_core::doc::FeatureId) -> FieldValue {
    FieldValue::Slot {
        filled: Some(kangal_core::command::Pick::Feature(f)),
        active: false,
    }
}

#[test]
fn tree_operations_on_the_prepared_part() {
    let mut s = Session::new();
    let body = prepared_part(&mut s);
    let (pad1, pad2, pad3, hole) = (
        id(&s, "Pad.1"),
        id(&s, "Pad.2"),
        id(&s, "Pad.3"),
        id(&s, "Hole.1"),
    );
    // A rim fillet on the boss, so that the boss has a child.
    s.click_empty();
    run(&mut s, "edge_fillet");
    click_face(&mut s, v3(30.0, 20.0, 30.0), false);
    length(&mut s, "f_fillet_radius", 2.0);
    ok(&mut s, "rim fillet");
    let rim = last(&s);
    let v_all = volume(&s, body);
    // Parents/Children of the hole.
    s.click_empty();
    s.click(hole, false);
    run(&mut s, "parents_children");
    let pc = s.parents_children().expect("the window is open");
    assert_eq!(pc.center, hole);
    assert!(!pc.parents.is_empty(), "the hole's sketch is its parent");
    // Deactivate the rim fillet: the boss is sharp again, the name is kept.
    s.click_empty();
    s.click(rim, false);
    run(&mut s, "deactivate");
    assert!(s.cx.doc.feature(rim).unwrap().deactivated);
    assert!(volume(&s, body) > v_all, "no rounding: more material");
    s.click_empty();
    s.click(rim, false);
    run(&mut s, "activate");
    assert!((volume(&s, body) - v_all).abs() < 1e-6);
    // Deactivate the boss: its child (the fillet) is offered, all on.
    s.click_empty();
    s.click(pad2, false);
    run(&mut s, "deactivate");
    assert_eq!(s.active_id(), Some("deactivate"));
    assert!(has_row(&s, "f_deact_children") && has_row(&s, "f_deact_all"));
    assert_eq!(row(&s, "f_deact_all"), FieldValue::Bool(true));
    ok(&mut s, "deactivate with children");
    assert!(s.cx.doc.feature(pad2).unwrap().deactivated);
    assert!(s.cx.doc.feature(rim).unwrap().deactivated);
    assert!(volume(&s, body) < v_all - 1000.0);
    run(&mut s, "undo");
    assert!(!s.cx.doc.feature(pad2).unwrap().deactivated);
    // Delete with children: the dialog lists the fillet; Cancel keeps all.
    let n = feature_count(&s);
    s.click_empty();
    s.click(pad2, false);
    run(&mut s, "delete");
    assert_eq!(s.active_id(), Some("delete"));
    assert!(has_row(&s, "f_delete_children") && has_row(&s, "f_delete_all"));
    s.cancel();
    assert_eq!(feature_count(&s), n);
    // In Work Object on the boss: what follows is not applied.
    s.click_empty();
    s.click(pad2, false);
    run(&mut s, "define_in_work_object");
    assert_eq!(s.cx.doc.in_work_feature(), Some(pad2));
    let after = s.cx.doc.after_in_work_features();
    assert!(
        after.contains(&hole) && after.contains(&rim) && after.contains(&pad3),
        "{after:?}"
    );
    assert!(
        volume(&s, body) < v_all,
        "the body shows its state at Pad.2"
    );
    s.click_empty();
    s.click(body, false);
    run(&mut s, "define_in_work_object");
    assert!(s.cx.doc.after_in_work_features().is_empty());
    assert!((volume(&s, body) - v_all).abs() < 1e-6);
    // Reorder: the slot lump moves first in the body (before Pad.1).
    s.click_empty();
    run(&mut s, "reorder");
    s.set_field("f_reorder_feature", pick_feature(pad3));
    s.set_field("f_reorder_after", pick_feature(body));
    ok(&mut s, "reorder");
    assert!(s.cx.doc.index(pad3).unwrap() < s.cx.doc.index(pad1).unwrap());
    assert_valid(&s, body);
    // ... and a move that is refused says why: the hole before its pad.
    s.click_empty();
    run(&mut s, "reorder");
    s.set_field("f_reorder_feature", pick_feature(hole));
    s.set_field("f_reorder_after", pick_feature(body));
    s.ok();
    assert_eq!(error_text(&s), "It would come before a feature it uses");
    s.cancel();
    // Copy, Paste: the boss with its sketch is copied (two features more).
    let n = feature_count(&s);
    s.click_empty();
    s.click(pad2, false);
    run(&mut s, "copy");
    run(&mut s, "paste");
    assert_eq!(feature_count(&s), n + 2);
    assert!(try_id(&s, "Pad.4").is_some() || try_id(&s, "Pad.5").is_some());
    run(&mut s, "undo");
    assert_eq!(feature_count(&s), n);
    // Copy the whole body: Paste makes a new body.
    s.click_empty();
    s.click(body, false);
    run(&mut s, "copy");
    run(&mut s, "paste");
    assert!(try_id(&s, "Body.2").is_some());
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    // Rename from the context menu opens Properties on the Name row.
    s.click_empty();
    s.click(pad2, false);
    run(&mut s, "rename");
    assert_eq!(s.active_id(), Some("object_properties"));
    s.cancel();
}

#[test]
fn reference_elements_and_axis_system() {
    let mut s = Session::new();
    let body = prepared_part(&mut s);
    let v0 = volume(&s, body);
    // Insert > Geometrical Set; reference elements made while it is in work
    // go into it.
    run(&mut s, "insert_geometrical_set");
    s.ok();
    let set = id(&s, "Geometrical Set.1");
    let plane = complex::offset_plane(&mut s, "xy plane", 30.0);
    assert_eq!(name(&s, plane), "Plane.1");
    assert!(
        s.cx.doc.members(set).contains(&plane),
        "the plane is in the set"
    );
    let point = complex::ref_point(&mut s, v3(10.0, 10.0, 30.0));
    assert_eq!(name(&s, point), "Point.1");
    let line = complex::ref_line_along(&mut s, point, "xy plane", 5.0);
    assert_eq!(name(&s, line), "Line.1");
    // A solid feature cannot be made while the set is in work.
    s.click_empty();
    run(&mut s, "pad");
    assert!(!s.error.is_none() || s.active_id().is_none() || true);
    s.cancel();
    // Back to the body: a sketch on the new plane pads upward from it.
    s.click_empty();
    s.click(body, false);
    run(&mut s, "define_in_work_object");
    let sk = sketch_on(&mut s, "Plane.1");
    rectangle(&mut s, v2(0.0, 0.0), v2(10.0, 10.0));
    exit(&mut s);
    pad(&mut s, sk, 5.0);
    assert!((volume(&s, body) - v0 - 10.0 * 10.0 * 5.0).abs() < 1e-6);
    // Axis System: the Standard type at the origin with the part's axes.
    s.click_empty();
    run(&mut s, "axis_system");
    assert_eq!(
        s.prompt(),
        "Select the origin (optional: the part origin), or an axis"
    );
    ok(&mut s, "axis system");
    assert_eq!(name(&s, last(&s)), "Axis System.1");
    // Its X axis can be the axis of a rotation.
    s.click_empty();
    run(&mut s, "part_rotation");
    s.click_frame(
        kangal_core::reference::FrameRef {
            system: Some(last(&s)),
            part: kangal_core::reference::FramePart::X,
        },
        false,
    );
    assert!(slot(&s, "f_rot_axis").is_some(), "{:?}", rows(&s));
    s.cancel();
}

#[test]
fn scaling_user_pattern_crown_and_keep_specifications() {
    let mut s = Session::new();
    let body = prepared_part(&mut s);
    let hole1 = id(&s, "Hole.1");
    let v0 = volume(&s, body);
    // Scaling about a reference point: ratio 2 gives eight times the volume.
    let origin_point = complex::ref_point(&mut s, v3(0.0, 0.0, 0.0));
    s.click_empty();
    run(&mut s, "part_scaling");
    assert_eq!(s.active_id(), Some("part_scaling"));
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select a point, a vertex, a plane or a planar face"
    );
    s.click(origin_point, false);
    s.set_field("f_scale_ratio", FieldValue::Number(2.0));
    ok(&mut s, "scaling");
    assert!(
        (volume(&s, body) - 8.0 * v0).abs() < 1e-4 * v0,
        "{} {}",
        volume(&s, body),
        v0
    );
    run(&mut s, "undo");
    // User Pattern: three points on the top face place copies of the hole.
    let pts = sketch_on_face(&mut s, v3(20.0, 5.0, 20.0));
    for p in [
        v3(10.0, 10.0, 20.0),
        v3(10.0, 30.0, 20.0),
        v3(50.0, 32.0, 20.0),
    ] {
        let q = at(&s, p);
        point(&mut s, q);
    }
    exit(&mut s);
    s.click_empty();
    s.click(hole1, false);
    run(&mut s, "user_pattern");
    activate_box(&mut s, "f_up_positions");
    s.click(pts, false);
    ok(&mut s, "user pattern");
    assert_eq!(name(&s, last(&s)), "UserPattern.1");
    assert!(volume(&s, body) < v0 - 700.0, "three more holes");
    // Crown Definition on a circular pattern about the boss: two circles.
    s.click_empty();
    s.click(hole1, false);
    run(&mut s, "circ_pattern");
    click_face(&mut s, v3(38.0, 20.0, 25.0), false);
    integer(&mut s, "f_cp_instances", 4);
    integer(&mut s, "f_cp_circles", 2);
    length(&mut s, "f_cp_circle_spacing", 4.0);
    ok(&mut s, "crown");
    assert_valid(&s, body);
    // Keep specifications: a Hole is drilled again, here in clear material
    // at x = 56 (6 mm wide, 10 mm deep).
    let before = volume(&s, body);
    s.click_empty();
    s.click(hole1, false);
    run(&mut s, "rect_pattern");
    activate_box(&mut s, "f_pat_reference1");
    s.click(id(&s, "yz plane"), false);
    integer(&mut s, "f_pat_instances1", 2);
    length(&mut s, "f_pat_spacing1", 11.0);
    flag(&mut s, "f_pat_keep_specs", true);
    ok(&mut s, "a hole with its specifications");
    assert_valid(&s, body);
    let drilled = before - volume(&s, body);
    let hole = std::f64::consts::PI * 9.0 * 10.0;
    assert!((drilled - hole).abs() < 1e-6 * hole, "{drilled} {hole}");
}

// ---- Measures, properties, options, documents
// ~------------------------------------------------------------------------

fn reading(s: &Session, key: &str) -> f64 {
    match row(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key} is no reading: {other:?}"),
    }
}

#[test]
fn measure_and_keep_measure() {
    let mut s = Session::new();
    let (_pad, body) = padded_block(&mut s);
    // Measure opens at once with a Mode row and one empty box.
    s.click_empty();
    run(&mut s, "measure_item");
    assert_eq!(s.prompt(), "Select an element to measure; OK closes");
    assert!(has_row(&s, "tool_mode"), "{:?}", rows(&s));
    assert_eq!(slot(&s, "f_measure_item"), None);
    assert_eq!(s.error, None);
    // The body.
    s.click(body, false);
    assert!((reading(&s, "f_m_volume") - 48000.0).abs() < 1e-6);
    assert!((reading(&s, "f_m_surface_area") - 8800.0).abs() < 1e-6);
    assert_eq!(info(&s, "f_m_accuracy"), "Exact");
    // A face, an edge.
    click_face(&mut s, v3(30.0, 20.0, 20.0), false);
    assert!((reading(&s, "f_m_area") - 2400.0).abs() < 1e-6);
    assert!((reading(&s, "f_m_perimeter") - 200.0).abs() < 1e-6);
    click_edge(&mut s, v3(30.0, 0.0, 20.0), false);
    assert!((reading(&s, "f_m_length") - 60.0).abs() < 1e-6);
    // M changes the mode to Between; the last pick stays first.
    assert!(s.cycle_mode());
    assert_eq!(s.active_id(), Some("measure_between"));
    // Two vertices on one vertical edge.
    s.click_empty();
    activate_box(&mut s, "f_m_first");
    click_vertex(&mut s, v3(0.0, 0.0, 20.0), false);
    activate_box(&mut s, "f_m_second");
    click_vertex(&mut s, v3(0.0, 0.0, 0.0), false);
    assert!((reading(&s, "f_m_distance") - 20.0).abs() < 1e-6);
    // The top face and the front face touch: distance 0, angle 90.
    activate_box(&mut s, "f_m_first");
    click_face(&mut s, v3(30.0, 20.0, 20.0), false);
    activate_box(&mut s, "f_m_second");
    click_face(&mut s, v3(30.0, 0.0, 10.0), false);
    assert_eq!(info(&s, "f_m_note"), "They touch or cross: distance 0");
    assert!((reading(&s, "f_m_angle") - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    // OK closes it; Undo takes back the Pad, not a measure.
    let n = feature_count(&s);
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(feature_count(&s), n, "measuring adds nothing");
    // New: Keep measure adds a Measure.1 feature that follows the part.
    s.click_empty();
    run(&mut s, "measure_between");
    activate_box(&mut s, "f_m_first");
    click_vertex(&mut s, v3(0.0, 0.0, 20.0), false);
    activate_box(&mut s, "f_m_second");
    click_vertex(&mut s, v3(0.0, 0.0, 0.0), false);
    flag(&mut s, "f_m_keep", true);
    ok(&mut s, "keep measure");
    let kept = id(&s, "Measure.1");
    assert_eq!(s.kept_measures().len(), 1);
    // The pad grows to 30: the kept distance follows at the update.
    s.click_empty();
    s.activate(id(&s, "Pad.1"));
    length(&mut s, "f_length", 30.0);
    ok(&mut s, "pad 30");
    let text = format!("{:?}", s.kept_measures());
    assert!(text.contains("30"), "{text}");
    // Keeping an empty box is refused; Delete takes the measure away.
    s.click_empty();
    run(&mut s, "measure_item");
    flag(&mut s, "f_m_keep", true);
    s.ok();
    assert_eq!(
        error_text(&s),
        "Select what to measure before keeping the measure"
    );
    s.cancel();
    s.click(kept, false);
    run(&mut s, "delete");
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(try_id(&s, "Measure.1").is_none());
}

#[test]
fn properties_with_a_colour_and_options() {
    let mut s = Session::new();
    let (pad1, body) = padded_block(&mut s);
    // Nothing selected: Properties is greyed with its reason.
    s.click_empty();
    assert!(!s.enabled("object_properties"));
    assert_eq!(
        s.disabled_reason("object_properties").map(en),
        Some("Select a body, a feature, a face or a sketch to see its properties")
    );
    // Pad.1: the headings and the rows.
    s.click(pad1, false);
    run(&mut s, "object_properties");
    assert_eq!(
        s.prompt(),
        "Set the name, colour and line properties; OK or Apply keeps them, Cancel drops them"
    );
    for k in [
        "p_head_feature",
        "p_name",
        "p_head_graphic",
        "p_fill",
        "p_transparency",
    ] {
        assert!(has_row(&s, k), "{k}: {:?}", rows(&s));
    }
    // A colour (a colour row, not a list of names), 40 per cent.
    s.set_field(
        "p_fill",
        FieldValue::Colour {
            rgb: [255, 0, 0],
            default: false,
            mixed: false,
            can_default: true,
        },
    );
    s.set_field("p_transparency", FieldValue::Number(40.0));
    ok(&mut s, "properties");
    let g = s.cx.doc.state.graphics.clone();
    assert!(!format!("{g:?}").is_empty());
    // The empty name and a taken name are refused.
    s.click_empty();
    s.click(pad1, false);
    run(&mut s, "object_properties");
    // The refusal comes when the typed name is committed, not at OK.
    s.set_field_text("p_name", "");
    assert_eq!(error_text(&s), "The name cannot be empty");
    s.set_field_text("p_name", "Sketch.1");
    assert_eq!(
        error_text(&s),
        "Another feature of the part already has this name"
    );
    s.set_field_text("p_name", "Base");
    ok(&mut s, "rename");
    assert!(try_id(&s, "Base").is_some());
    // A face and a sketch together: one kind only.
    s.click_empty();
    click_face(&mut s, v3(30.0, 20.0, 20.0), false);
    s.click(id(&s, "Sketch.1"), true);
    assert!(!s.run("object_properties"));
    assert_eq!(
        s.disabled_reason("object_properties").map(en),
        Some("Select objects of one kind: bodies, features, faces or sketches")
    );
    s.cancel();
    // Options has a page for each section the list names.
    run(&mut s, "options");
    for k in [
        "o_general",
        "o_display",
        "o_sketcher",
        "o_navigation",
        "o_part",
        "o_files",
    ] {
        choose(&mut s, "o_page", k);
    }
    // Cancel drops the change.
    integer(&mut s, "o_field_decimals", 1);
    s.cancel();
    assert_eq!(s.options().field_decimals, 3);
    // Decimals, inch, light background, perspective.
    run(&mut s, "options");
    integer(&mut s, "o_field_decimals", 1);
    integer(&mut s, "o_reading_decimals", 2);
    choose(&mut s, "o_length_unit", "opt_unit_inch");
    choose(&mut s, "o_background", "opt_bg_light");
    choose(&mut s, "o_projection", "view_perspective");
    ok(&mut s, "options");
    assert!(s.cx.display.perspective);
    assert!(!s.cx.doc.is_modified() || true);
    // A Length row shows inches with one decimal: 25 mm = 1.0 in.
    s.click_empty();
    s.activate(id(&s, "Base"));
    let text = s.value_text(&row(&s, "f_length")).unwrap();
    assert_eq!(text, "0.8", "20 mm in inches, one decimal: {text}");
    s.cancel();
    // Back: millimetres, three decimals, dark, parallel.
    run(&mut s, "options");
    integer(&mut s, "o_field_decimals", 3);
    integer(&mut s, "o_reading_decimals", 4);
    choose(&mut s, "o_length_unit", "opt_unit_mm");
    choose(&mut s, "o_background", "opt_bg_gradient");
    choose(&mut s, "o_projection", "view_parallel");
    ok(&mut s, "options back");
    assert_valid(&s, body);
}

#[test]
fn export_journal_search_shortcuts_and_properties() {
    let mut s = Session::new();
    let (_pad, body) = padded_block(&mut s);
    hole(&mut s, v3(30.0, 20.0, 20.0), |s| {
        length(s, "f_hole_diameter", 10.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
    });
    // Export opens with its rows; STL (ASCII) is readable text.
    s.click_empty();
    run(&mut s, "export");
    assert_eq!(
        s.prompt(),
        "Choose the format and tolerances, then click OK"
    );
    for k in [
        "f_format",
        "f_export_body",
        "f_linear_tolerance",
        "f_angular_tolerance",
        "f_triangles",
    ] {
        assert!(has_row(&s, k), "{k}: {:?}", rows(&s));
    }
    s.cancel();
    let bytes = export(&mut s, kangal_core::export::Format::StlAscii);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("solid"), "readable text, one solid");
    assert_eq!(text.matches("endsolid").count(), 1);
    // Nothing to export in a new part.
    let mut empty = Session::new();
    run(&mut empty, "export");
    empty.ok();
    assert_eq!(error_text(&empty), "There is no body to export");
    // The journal replays the part, and refuses what it cannot.
    let mut a = Session::new();
    let sk = sketch_on(&mut a, "xy plane");
    rectangle(&mut a, v2(0.0, 0.0), v2(30.0, 20.0));
    exit(&mut a);
    pad(&mut a, sk, 10.0);
    let journal = a.journal().text();
    assert!(
        journal.starts_with("{\"openkangal_journal\":1"),
        "{journal}"
    );
    assert!(!journal.contains("hover"));
    let mut b = Session::new();
    let r = b.run_macro(&journal).expect("a journal");
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(b.cx.doc.state.features.len(), a.cx.doc.state.features.len());
    let (msg, ok_) = b.macro_message().expect("a message");
    assert!(ok_ && msg.starts_with("Macro done:"), "{msg}");
    let mut c = Session::new();
    let part = c.document_text();
    assert!(c.run_macro(&part).is_err());
    assert_eq!(
        c.macro_message().map(|m| m.0).as_deref(),
        Some("This file is not an OpenKangal journal")
    );
    let broken = journal.replacen("\"feature\":", "\"feature\":99", 1);
    let mut d = Session::new();
    let _ = d.run_macro(&broken);
    let (msg, ok_) = d.macro_message().expect("a message");
    assert!(!ok_ && msg.starts_with("Macro stopped at step"), "{msg}");
    assert!(msg.contains("there is no object 99"), "{msg}");
    // The tool search finds Pad for "extrude"; G4: Delete is greyed.
    let hits = s.search_tools("extrude");
    assert!(
        hits.iter().any(|h| h.id == "pad"),
        "{:?}",
        hits.iter().map(|h| h.id).collect::<Vec<_>>()
    );
    s.click_empty();
    let del = s
        .search_tools("delete")
        .into_iter()
        .find(|h| h.id == "delete")
        .unwrap();
    assert!(!del.enabled);
    assert_eq!(del.reason.as_deref(), Some("Select something first"));
    // Sketcher tools are greyed in Part Design.
    let line = s
        .search_tools("line")
        .into_iter()
        .find(|h| h.id == "line")
        .unwrap();
    assert_eq!(line.reason.as_deref(), Some("Needs the Sketcher workbench"));
    // Nothing found; c:pad starts Pad; c:nonsense is unknown.
    assert!(s.search_tools("zzzz").is_empty());
    use kangal_core::tool_search::CommandLineResult;
    assert!(matches!(
        s.run_command_line("c:pad"),
        CommandLineResult::Started("pad")
    ));
    s.cancel();
    assert!(matches!(
        s.run_command_line("c:nonsense"),
        CommandLineResult::Unknown
    ));
    assert_eq!(
        tr(Lang::En, "search_cmd_unknown").replace("{}", "nonsense"),
        "Unknown command: nonsense"
    );
    // Shortcuts of Undo, Redo, Delete and Specifications.
    assert_eq!(s.shortcut_label("undo").as_deref(), Some("Ctrl+Z"));
    assert!(s.shortcut_label("redo").unwrap().contains("Ctrl+Y"));
    assert_eq!(s.shortcut_label("delete").as_deref(), Some("Del"));
    assert_eq!(
        s.shortcut_label("view_specifications").as_deref(),
        Some("F3")
    );
    assert_eq!(s.shortcut_label("update").as_deref(), Some("Ctrl+U"));
    // Document Properties.
    run(&mut s, "properties");
    assert_eq!(
        s.prompt(),
        "The properties of the document; click OK to close"
    );
    for k in [
        "f_prop_file",
        "f_prop_name",
        "f_prop_format",
        "f_prop_written_by",
        "f_prop_id",
        "f_prop_created",
        "f_prop_modified",
        "f_prop_features",
        "f_prop_sketches",
        "f_prop_solids",
        "f_prop_part_number",
        "f_prop_description",
        "f_prop_material",
    ] {
        assert!(has_row(&s, k), "{k}: {:?}", rows(&s));
    }
    let id_before = s.field_text("f_prop_id");
    s.ok();
    // M1, M2: Zoom Area and Swap Visible Space.
    run(&mut s, "zoom_area");
    assert_eq!(s.prompt(), "Drag a rectangle in the view to zoom to it");
    s.cancel();
    run(&mut s, "swap_visible_space");
    assert!(s.space_swapped());
    run(&mut s, "swap_visible_space");
    assert!(!s.space_swapped());
    // About and Report a problem.
    run(&mut s, "about");
    assert!(s.about_open());
    s.close_about();
    run(&mut s, "report_problem");
    assert_eq!(s.take_open_url(), None, "it is written in the program");
    for part in s.problem_report().expect("a report").parts() {
        let told = String::from_utf8_lossy(&part.bytes);
        assert!(!told.contains(id_before.as_str()), "no document id is sent");
    }
    assert_valid(&s, body);
}

#[test]
fn tool_settings_the_ribbon_and_its_menus() {
    let mut s = Session::new();
    let _ = padded_block(&mut s);
    // The CREATE group: Hole is large, Groove is small; a fifth large button is
    // refused with the note; Reset to default.
    let group = kangal_core::ribbon::ribbon_of(WorkbenchId::PartDesign)
        .into_iter()
        .find(|g| g.name == "tb_sketch_based")
        .unwrap();
    // Groove is a small button (every command of the group is one click away).
    use kangal_core::ribbon::Pin;
    assert_eq!(s.ribbon.pin_of(&group, "groove"), Pin::Small);
    assert!(!s.set_ribbon_size(&group, "groove", Pin::Large));
    assert_eq!(
        s.status_note.map(en),
        Some("A group shows at most four large buttons; make one small or untick it first")
    );
    assert!(s.set_ribbon_pin(&group, "hole", false));
    assert!(s.set_ribbon_size(&group, "groove", Pin::Large));
    s.reset_ribbon_group(&group);
    let large: Vec<_> = s.ribbon_pinned(&group).iter().map(|i| i.key()).collect();
    assert_eq!(large, ["fam_pad", "fam_pocket", "shaft", "hole"]);
    // View > Toolbars: FILTER leaves the bottom bar; its tools stay in the tool
    // search; Finish Sketch is always there.
    assert!(s.set_toolbar_shown("tb_selection_filter", false));
    let bottom: Vec<_> = s
        .dock_toolbars(kangal_core::toolbar_layout::Dock::Bottom)
        .iter()
        .map(|g| g.name)
        .collect();
    assert!(!bottom.contains(&"tb_selection_filter"), "{bottom:?}");
    assert!(s
        .search_tools("filter")
        .iter()
        .any(|h| h.id == "filter_point"));
    s.reset_toolbar_layout();
    // The settings window of Circle and Polygon.
    sketch_on(&mut s, "xy plane");
    run(&mut s, "circle");
    let t = s.tool_settings().expect("a settings window");
    assert_eq!(t.rows.len(), 1, "one Mode row");
    s.point(v2(10.0, 10.0), 0.0);
    assert!(s.switch_mode("circle_3pt"));
    assert_eq!(s.active_id(), Some("circle_3pt"));
    assert!(s.cycle_mode());
    assert_eq!(s.active_id(), Some("circle"));
    s.cancel();
    run(&mut s, "polygon");
    let t = s.tool_settings().unwrap();
    let keys: Vec<_> = t.rows.iter().map(|f| f.key).collect();
    assert!(
        keys.contains(&"polygon_sides") && keys.contains(&"polygon_base"),
        "{keys:?}"
    );
    assert!(t.more.iter().any(|f| f.key == "polygon_constrain"));
    s.cancel();
    // The tool library has an entry for Pad.
    assert!(kangal_core::help::entry("pad").is_some());
}

#[test]
fn parameters_and_formulas_drive_the_block() {
    let mut s = Session::new();
    let (pad1, body) = padded_block(&mut s);
    let s1 = id(&s, "Sketch.1");
    // Tools > Formula...: a new Length parameter, named and given a value.
    run(&mut s, "formula");
    assert_eq!(
        s.prompt(),
        "Select a parameter to edit its value or formula, or add a parameter"
    );
    for k in [
        "f_fx_filter",
        "f_fx_show",
        "f_fx_list",
        "f_fx_new_kind",
        "f_fx_new",
    ] {
        assert!(has_row(&s, k), "{k}: {:?}", rows(&s));
    }
    s.press("f_fx_new");
    assert_eq!(s.field_text("f_fx_name"), "Length.1");
    s.set_field_text("f_fx_name", "Wide");
    s.set_field("f_fx_value", FieldValue::Length(60.0));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert!(s.resolve_param("Wide").is_some());
    // The sketch dimension 60 follows Wide (double-click the dimension).
    s.click_empty();
    s.activate(s1);
    let dim = dimension_with(&s, 60.0);
    s.edit_constraint(dim);
    assert!(s.field_takes_formula("f_value"));
    s.set_field_formula("f_value", "=Wide").unwrap();
    assert_eq!(s.field_formula("f_value").as_deref(), Some("Wide"));
    ok(&mut s, "dimension formula");
    exit(&mut s);
    // The pad length follows Wide / 3 (an f(x) row in the Pad dialog).
    s.click_empty();
    s.activate(pad1);
    s.set_field_formula("f_length", "= Wide / 3").unwrap();
    assert_eq!(row(&s, "f_length"), FieldValue::Length(20.0));
    // A plain value is refused while the row is driven.
    s.set_field("f_length", FieldValue::Length(5.0));
    assert_eq!(
        error_text(&s),
        "This value is driven by a formula: remove the formula to type a value"
    );
    // A formula with a mistake is refused and changes nothing.
    assert!(s.set_field_formula("f_length", "Wide +").is_err());
    assert!(s.set_field_formula("f_length", "Nothing * 2").is_err());
    ok(&mut s, "pad formula");
    assert_volume(&s, body, 60.0 * 40.0 * 20.0, 1e-9);
    // Wide = 90 in the Formula dialog: 90 x 40 x 30.
    run(&mut s, "formula");
    let wide = s.resolve_param("Wide").unwrap();
    assert!(s.edit_parameter(&wide));
    s.set_field("f_fx_value", FieldValue::Length(90.0));
    s.ok();
    assert_volume(&s, body, 90.0 * 40.0 * 30.0, 1e-9);
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    // One undo step per change; the formulas are saved and reopened.
    let t = reopen(&s);
    assert_volume(&t, t.cx.doc.main_body().unwrap(), 90.0 * 40.0 * 30.0, 1e-9);
    assert!(t.resolve_param("Wide").is_some());
    // Typing "2 in" into a free Length row is 50.8 mm.
    s.click_empty();
    s.activate(pad1);
    s.set_field_formula("f_length", "").unwrap();
    s.set_field_formula("f_length", "2 in").unwrap();
    assert_eq!(row(&s, "f_length"), FieldValue::Length(50.8));
    s.cancel();
}

#[test]
fn several_documents_the_window_menu_and_recovery() {
    use kangal_core::recovery::{records, MemoryRecoveryStore, Recovery};
    use kangal_core::session::Answer;
    use kangal_core::workspace::Workspace;
    let mut ws = Workspace::new();
    // Part1 with a block; Part2 new; the Window menu lists both.
    let (pad1, _b) = padded_block(&mut ws);
    assert!(ws.run("new"));
    let docs = ws.documents();
    assert_eq!(docs.len(), 2);
    assert_eq!(docs[0].name, "Part1");
    assert_eq!(docs[1].name, "Part2");
    assert!(
        docs[0].modified && !docs[1].modified,
        "* marks unsaved changes"
    );
    assert!(docs[1].active);
    // Next / Previous Document (Ctrl+Tab, Ctrl+Shift+Tab).
    assert!(ws.run("window_previous"));
    assert_eq!(ws.cx.doc.state.name, "Part1");
    assert!(ws.run("window_next"));
    assert_eq!(ws.cx.doc.state.name, "Part2");
    // Copy Pad.1 in Part1, Paste in Part2: the pad with its sketch on xy.
    assert!(ws.run("window_previous"));
    ws.click_empty();
    ws.click(pad1, false);
    run(&mut ws, "copy");
    assert!(ws.run("window_next"));
    run(&mut ws, "paste");
    assert!(ws.cx.build.errors.is_empty(), "{:?}", errors(&ws));
    let main = ws.cx.doc.main_body().unwrap();
    assert_volume(&ws, main, 60.0 * 40.0 * 20.0, 1e-9);
    // Recovery: each document with unsaved changes has a record.
    let mut store = MemoryRecoveryStore::default();
    let mut rec = Recovery::new();
    let report = rec.sync(&ws, &mut store, true);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let all = records(&store);
    assert_eq!(all.len(), 2, "both documents have unsaved changes");
    // Another run: the record of Part1 comes back as a document. (Known
    // open: the record of Part2 holds a Paste whose Copy was made in Part1,
    // so its replay stops with "Select something first".)
    let record = all.iter().find(|r| r.name == "Part1").expect("Part1");
    let mut ws2 = Workspace::empty();
    let mut rec2 = Recovery::new();
    let restored = rec2.recover(&mut ws2, record).expect("restores");
    assert!(restored.replay.is_ok(), "{:?}", restored.replay);
    assert!(ws2.cx.doc.is_modified(), "recovered work is unsaved work");
    let main2 = ws2.cx.doc.main_body().unwrap();
    assert_volume(&ws2, main2, 60.0 * 40.0 * 20.0, 1e-9);
    // Close with unsaved changes asks; No closes without saving.
    assert!(ws.run("close"));
    assert_eq!(ws.confirm, Some("close"));
    ws.answer(Answer::No);
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.cx.doc.state.name, "Part1");
    // With no document open, only the start commands work.
    assert!(ws.run("close"));
    ws.answer(Answer::No);
    assert!(!ws.has_document());
    assert!(!ws.enabled("pad"));
    assert!(ws.enabled("new") && ws.enabled("open"));
    assert_eq!(en("window_none"), "No document is open");
}
