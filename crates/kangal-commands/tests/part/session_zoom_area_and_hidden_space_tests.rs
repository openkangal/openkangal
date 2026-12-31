// SPDX-License-Identifier: AGPL-3.0-or-later
//! Zoom Area, Swap Visible Space and Point by Using Coordinates: the three
//! tools of the View menu and the Point tool's second mode, driven like a
//! user.

use crate::command::{FieldValue, Pick, SelItem, ViewRequest};
use crate::common::plates::pad_of;
use crate::doc::{FeatureId, FeatureKind};
use crate::journal::Step;
use crate::session::{Session, MODE_ROW};
use crate::sketch::{ConstraintKind, Geom, Part, Ref, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn steps(s: &Session) -> Vec<Step> {
    s.journal().steps
}

// ---- Zoom Area ----------------------------------------------------------------

#[test]
fn zoom_area_asks_the_camera_for_the_dragged_rectangle() {
    let mut s = Session::new();
    s.cx.view_requests.clear();
    assert!(s.run("zoom_area"));
    assert_eq!(s.active_id(), Some("zoom_area"));
    assert!(s.wants_area());
    // The corners may come in any order; the rectangle is normalised.
    assert!(s.drag_area(v(0.75, 0.5), v(0.25, 0.25)));
    assert_eq!(
        s.cx.view_requests,
        vec![ViewRequest::ZoomArea {
            min: v(0.25, 0.25),
            max: v(0.75, 0.5),
        }]
    );
    assert_eq!(s.active_id(), None, "one-shot: it ends after one rectangle");
    // Without the tool a drag asks for nothing.
    s.cx.view_requests.clear();
    assert!(!s.drag_area(v(0.1, 0.1), v(0.9, 0.9)));
    assert!(s.cx.view_requests.is_empty());
}

#[test]
fn zoom_area_is_clamped_to_the_view_and_ignores_a_click() {
    let mut s = Session::new();
    s.cx.view_requests.clear();
    assert!(s.run("zoom_area"));
    assert!(s.drag_area(v(-0.5, 0.2), v(0.5, 1.5)));
    assert_eq!(
        s.cx.view_requests,
        vec![ViewRequest::ZoomArea {
            min: v(0.0, 0.2),
            max: v(0.5, 1.0),
        }]
    );
    // A click is a rectangle too small to zoom to: nothing, and it ends.
    s.cx.view_requests.clear();
    assert!(s.run("zoom_area"));
    assert!(!s.drag_area(v(0.4, 0.4), v(0.4, 0.4)));
    assert!(s.cx.view_requests.is_empty());
    assert_eq!(s.active_id(), None);
    // A hair-thin rectangle is no zoom either.
    assert!(s.run("zoom_area"));
    assert!(!s.drag_area(v(0.1, 0.4), v(0.9, 0.4005)));
    assert!(s.cx.view_requests.is_empty());
}

#[test]
fn zoom_area_is_cancelled_by_esc_and_works_in_the_sketcher() {
    let mut s = Session::new();
    s.cx.view_requests.clear();
    assert!(s.run("zoom_area"));
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert!(s.cx.view_requests.is_empty());
    // In the Sketcher it ends the sketch tool that was running.
    let xy = s.cx.doc.state.features[0].id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    assert!(s.run("line"));
    s.cx.view_requests.clear();
    assert!(s.enabled("zoom_area"));
    assert!(s.run("zoom_area"));
    assert_eq!(s.active_id(), Some("zoom_area"));
    assert!(s.drag_area(v(0.2, 0.2), v(0.6, 0.5)));
    assert_eq!(s.cx.view_requests.len(), 1);
    assert!(s.cx.active_sketch.is_some(), "still in the Sketcher");
}

#[test]
fn zoom_area_is_a_camera_move_and_not_journalled() {
    let mut s = Session::new();
    let before = steps(&s).len();
    assert!(s.run("zoom_area"));
    assert!(s.drag_area(v(0.2, 0.2), v(0.6, 0.5)));
    assert!(s.run("zoom_area"));
    s.cancel();
    assert_eq!(steps(&s).len(), before, "{:?}", steps(&s));
}

// ---- Swap Visible Space ---------------------------------------------------------

/// A padded block whose body is hidden: (session, body).
fn hidden_body() -> (Session, FeatureId) {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 20.0, 10.0, None);
    let body = s.cx.build.shapes[0].feature;
    s.click(body, false);
    assert!(s.run("hide_show"));
    assert!(s.cx.doc.feature(body).unwrap().hidden);
    s.click_empty();
    (s, body)
}

#[test]
fn swapping_the_visible_space_shows_only_what_was_hidden() {
    let (mut s, body) = hidden_body();
    assert!(s.visible().solids.is_empty(), "hidden in the shown space");
    assert_eq!(s.visible().planes.len(), 3);
    assert_eq!(s.checked("swap_visible_space"), Some(false));
    let before = s.generation;
    assert!(s.run("swap_visible_space"));
    assert_eq!(s.checked("swap_visible_space"), Some(true));
    assert_ne!(s.generation, before, "the view draws again");
    let shown = s.visible();
    assert_eq!(
        shown.solids.iter().map(|b| b.feature).collect::<Vec<_>>(),
        vec![body],
        "the hidden body is the only solid"
    );
    assert!(shown.planes.is_empty(), "the planes are in the shown space");
    // The pad hid its sketch: it is in the swapped space too.
    let hidden_sketches: Vec<FeatureId> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| f.hidden && matches!(f.kind, FeatureKind::Sketch(_)))
            .map(|f| f.id)
            .collect();
    assert_eq!(
        shown.sketches.iter().map(|k| k.id).collect::<Vec<_>>(),
        hidden_sketches
    );
    // Picking follows the same rule.
    assert!(s.is_shown(body));
    assert!(!s.is_shown(s.cx.doc.state.features[0].id));
    // The tree (the document) is untouched.
    assert!(s.cx.doc.feature(body).unwrap().hidden);
    // Swapping back restores the shown space.
    assert!(s.run("swap_visible_space"));
    assert!(s.visible().solids.is_empty());
    assert_eq!(s.visible().planes.len(), 3);
}

#[test]
fn hide_show_in_the_swapped_space_brings_the_element_back() {
    let (mut s, body) = hidden_body();
    assert!(s.run("swap_visible_space"));
    s.click(body, false);
    assert!(s.run("hide_show"));
    assert!(!s.cx.doc.feature(body).unwrap().hidden);
    assert!(s.visible().solids.is_empty(), "it left the swapped space");
    assert!(s.run("swap_visible_space"));
    assert_eq!(s.visible().solids.len(), 1, "and is in the shown space");
}

#[test]
fn the_swapped_space_is_session_state_and_ends_with_new_and_open() {
    let (mut s, _) = hidden_body();
    assert!(s.run("swap_visible_space"));
    let text = s.document_text();
    assert!(!text.contains("swapped"), "not stored in the file");
    // Opening a document starts in the shown space.
    assert!(s.opened(&text, None));
    assert_eq!(s.checked("swap_visible_space"), Some(false));
    assert!(s.visible().solids.is_empty());
    // So does New.
    assert!(s.run("swap_visible_space"));
    assert!(s.run("new") || s.confirm.is_some());
    if s.confirm.is_some() {
        s.answer(crate::session::Answer::No);
    }
    assert_eq!(s.checked("swap_visible_space"), Some(false));
}

#[test]
fn the_swapped_space_is_for_part_design_only() {
    let mut s = Session::new();
    let xy = s.cx.doc.state.features[0].id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(!s.enabled("swap_visible_space"), "not in the Sketcher");
    assert!(s.run("exit_sketch"));
    assert!(s.enabled("swap_visible_space"));
    // Swapped, then into the Sketcher: it shows the shown space again.
    assert!(s.run("swap_visible_space"));
    s.activate(
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| matches!(f.kind, FeatureKind::Sketch(_)))
            .unwrap()
            .id,
    );
    assert!(!s.space_swapped());
}

#[test]
fn swapping_the_space_is_a_step_of_the_journal() {
    let (mut s, _) = hidden_body();
    let before = steps(&s).len();
    assert!(s.run("swap_visible_space"));
    assert!(matches!(
        steps(&s).last(),
        Some(Step::Run { command, .. }) if command == "swap_visible_space"
    ));
    assert_eq!(steps(&s).len(), before + 1);
}

// ---- Point by Using Coordinates -------------------------------------------------

/// The Sketcher on the xy plane.
fn sketcher() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = s.cx.doc.state.features[0].id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    (s, sketch)
}

fn points(s: &Session, sketch: FeatureId) -> Vec<DVec2> {
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .elements
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Point { p } => Some(p),
            _ => None,
        })
        .collect()
}

fn set_length(s: &mut Session, key: &str, v: f64) {
    s.set_field(key, FieldValue::Length(v));
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

#[test]
fn point_by_coordinates_is_a_mode_of_the_point_tool() {
    let (mut s, _) = sketcher();
    assert!(s.run("point"));
    // The settings window has the mode row (two modes), and switches.
    let settings = s.tool_settings().expect("a mode row");
    let FieldValue::Choice { options, selected } = settings.rows[0].value else {
        panic!("{:?}", settings.rows[0]);
    };
    assert_eq!(settings.rows[0].key, MODE_ROW);
    assert_eq!(options, ["point", "point_coordinates"]);
    assert_eq!(selected, 0);
    s.set_field(
        MODE_ROW,
        FieldValue::Choice {
            options,
            selected: 1,
        },
    );
    assert_eq!(s.active_id(), Some("point_coordinates"));
    assert!(s.request().dialog);
    // The dialog has the mode row first; back to clicking.
    assert_eq!(s.dialog().unwrap()[0].key, MODE_ROW);
    s.set_field(
        MODE_ROW,
        FieldValue::Choice {
            options,
            selected: 0,
        },
    );
    assert_eq!(s.active_id(), Some("point"));
    // The id starts the tool in that mode directly, and the ribbon's one
    // Point button shows the mode used last.
    s.cancel();
    assert!(s.run("point_coordinates"));
    assert_eq!(s.active_id(), Some("point_coordinates"));
    assert!(!s.run("zoom_area") || s.active_id() == Some("zoom_area"));
}

#[test]
fn point_by_coordinates_cartesian_from_the_origin_is_dimensioned() {
    let (mut s, sketch) = sketcher();
    assert!(s.run("point_coordinates"));
    assert!(s.dialog().is_some());
    set_length(&mut s, "pc_h", 12.5);
    set_length(&mut s, "pc_v", -4.0);
    // The preview is the point itself.
    assert_eq!(s.rubber().len(), 1);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    assert_eq!(points(&s, sketch), vec![v(12.5, -4.0)]);
    let sk = s.cx.doc.sketch(sketch).unwrap();
    let dims: Vec<(Geom, f64)> = sk
        .constraints
        .iter()
        .filter_map(|c| match &c.kind {
            ConstraintKind::Distance { b, value, .. } => Some((b.geom, *value)),
            _ => None,
        })
        .collect();
    assert_eq!(
        dims,
        vec![(Geom::VAxis, 12.5), (Geom::HAxis, 4.0)],
        "H is the distance to the V axis, V the distance to the H axis"
    );
    // The point stays where the dimensions put it after the solve.
    assert_eq!(points(&s, sketch), vec![v(12.5, -4.0)]);
    // One undo step removes the point and its dimensions.
    assert!(s.run("undo"));
    assert!(points(&s, sketch).is_empty());
    assert!(s.cx.doc.sketch(sketch).unwrap().constraints.is_empty());
}

#[test]
fn a_value_of_zero_has_no_dimension() {
    let (mut s, sketch) = sketcher();
    assert!(s.run("point_coordinates"));
    set_length(&mut s, "pc_h", 7.0);
    s.ok();
    assert_eq!(points(&s, sketch), vec![v(7.0, 0.0)]);
    let n = s.cx.doc.sketch(sketch).unwrap().constraints.len();
    assert_eq!(n, 1, "only the H dimension");
}

/// Draws a point at (3, 4) and selects it.
fn with_a_selected_point(s: &mut Session, sketch: FeatureId) -> Ref {
    assert!(s.run("point"));
    s.point(v(3.0, 4.0), 0.0);
    s.cancel();
    let id = s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id;
    let at = Ref::start(id);
    s.cx.selection = vec![SelItem::Point { sketch, at }];
    at
}

#[test]
fn point_by_coordinates_from_a_selected_point_keeps_h_and_v_dimensions() {
    let (mut s, sketch) = sketcher();
    let at = with_a_selected_point(&mut s, sketch);
    assert!(s.run("point_coordinates"));
    // The selected point filled the reference box, and the note says so.
    assert_eq!(
        field(&s, "pc_reference"),
        FieldValue::Slot {
            filled: Some(Pick::Sketch(at)),
            active: false
        }
    );
    assert!(s.field_text("pc_note").contains("(3, 4)"));
    set_length(&mut s, "pc_h", 2.0);
    set_length(&mut s, "pc_v", -1.0);
    assert_eq!(s.rubber()[0], SketchEntity::Point { p: v(5.0, 3.0) });
    s.ok();
    assert_eq!(points(&s, sketch), vec![v(3.0, 4.0), v(5.0, 3.0)]);
    // The offset stays as a horizontal and a vertical distance from the
    // reference point (Measure Direction), both on the side it was made on.
    let kinds: Vec<_> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .map(|c| c.kind.clone())
            .collect();
    assert!(
        matches!(
            kinds.as_slice(),
            [
                ConstraintKind::DirectedDistance { value: h, side: 1, dir: crate::sketch::Measure::Horizontal, .. },
                ConstraintKind::DirectedDistance { value: w, side: -1, dir: crate::sketch::Measure::Vertical, .. },
            ] if (h - 2.0).abs() < 1e-9 && (w - 1.0).abs() < 1e-9
        ),
        "{kinds:?}"
    );
    // Emptying the box goes back to the origin.
    assert!(s.run("point_coordinates"));
    assert!(s.field_text("pc_note").contains("origin"));
}

#[test]
fn point_by_coordinates_polar_is_not_constrained() {
    let (mut s, sketch) = sketcher();
    assert!(s.run("point_coordinates"));
    s.set_field(
        "pc_system",
        FieldValue::Choice {
            options: &["pc_cartesian", "pc_polar"],
            selected: 1,
        },
    );
    // Radius and Angle replace H and V.
    assert!(matches!(field(&s, "pc_radius"), FieldValue::Length(_)));
    assert!(matches!(field(&s, "pc_angle"), FieldValue::Angle(_)));
    assert!(s
        .dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "pc_h" && f.key != "pc_v"));
    set_length(&mut s, "pc_radius", 10.0);
    s.set_field("pc_angle", FieldValue::Angle(std::f64::consts::FRAC_PI_2));
    s.ok();
    let p = points(&s, sketch)[0];
    assert!(p.distance(v(0.0, 10.0)) < 1.0e-9, "{p:?}");
    assert!(s.cx.doc.sketch(sketch).unwrap().constraints.is_empty());
    // Polar from a selected point: the point is the pole.
    let at = with_a_selected_point(&mut s, sketch);
    let _ = at;
    assert!(s.run("point_coordinates"));
    s.set_field(
        "pc_system",
        FieldValue::Choice {
            options: &["pc_cartesian", "pc_polar"],
            selected: 1,
        },
    );
    set_length(&mut s, "pc_radius", 5.0);
    s.set_field("pc_angle", FieldValue::Angle(0.0));
    s.ok();
    assert!(points(&s, sketch)
        .iter()
        .any(|p| p.distance(v(8.0, 4.0)) < 1.0e-9));
}

#[test]
fn point_by_coordinates_from_a_selected_origin_counts_as_the_origin() {
    let (mut s, sketch) = sketcher();
    s.cx.selection = vec![SelItem::Point {
        sketch,
        at: Ref {
            geom: Geom::Origin,
            part: Part::Start,
        },
    }];
    assert!(s.run("point_coordinates"));
    assert!(s.field_text("pc_note").contains("origin"));
    set_length(&mut s, "pc_h", 1.0);
    set_length(&mut s, "pc_v", 2.0);
    s.ok();
    assert_eq!(points(&s, sketch), vec![v(1.0, 2.0)]);
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().constraints.len(), 2);
}

#[test]
fn point_by_coordinates_is_recorded_and_replays() {
    let (mut s, sketch) = sketcher();
    assert!(s.run("point_coordinates"));
    set_length(&mut s, "pc_h", 6.0);
    set_length(&mut s, "pc_v", 2.0);
    s.ok();
    let journal = s.journal();
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert_eq!(result.failure, None);
    let sketch2 = t.cx.active_sketch.unwrap();
    assert_eq!(points(&t, sketch2), points(&s, sketch));
}
