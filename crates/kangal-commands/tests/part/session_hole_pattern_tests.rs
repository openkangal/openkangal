// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hole and pattern usability on a gearbox housing flange: threaded holes from
//! the metric table, a hole concentric to a boss edge that follows the boss,
//! User Pattern right after a Hole, and the parked positions sketch; each with
//! undo / redo and save / open.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind, ThreadStandard};
use crate::hole::point_of;
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Geom, Part, Ref, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::curve::Curve;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn mm(v: f64) -> FieldValue {
    FieldValue::Length(v)
}

fn row(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn length(s: &Session, key: &str) -> f64 {
    match row(s, key) {
        Some(FieldValue::Length(v)) => v,
        other => panic!("{key}: {other:?}"),
    }
}

fn choice_index(s: &Session, key: &str) -> usize {
    match row(s, key) {
        Some(FieldValue::Choice { selected, .. }) => selected,
        other => panic!("{key}: {other:?}"),
    }
}

/// A pad of the sketch just made on the xy plane.
fn pad(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", mm(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn sketch_xy(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    s.cx.active_sketch.expect("the plane was accepted")
}

/// The flange (120 x 80 x 12) with a boss of radius 14 and height 20 whose
/// centre is held 30 and 40 from the axes by two dimensions. Returns the
/// boss pad and the dimension of its horizontal position.
fn housing(s: &mut Session) -> (FeatureId, FeatureId, crate::sketch::ConstraintId) {
    let sk = sketch_xy(s);
    let plate = [v(0.0, 0.0), v(120.0, 0.0), v(120.0, 80.0), v(0.0, 80.0)];
    for i in 0..4 {
        s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Line {
            a: plate[i],
            b: plate[(i + 1) % 4],
        });
    }
    pad(s, 12.0);
    let sk = sketch_xy(s);
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    let boss = sketch.add(SketchEntity::Circle {
        center: v(30.0, 40.0),
        radius: 14.0,
    });
    let mut dims = Vec::new();
    for (axis, value) in [(Geom::VAxis, 30.0), (Geom::HAxis, 40.0)] {
        let kind = ConstraintKind::Distance {
            a: Ref::center(boss),
            b: Ref {
                geom: axis,
                part: Part::Curve,
            },
            value,
            side: 1,
        };
        let kind = crate::constrain::on_current_branch(sketch, kind);
        dims.push(sketch.constrain(kind));
    }
    let pad = pad(s, 20.0);
    (sk, pad, dims[0])
}

/// The top face of the boss (the end cap of its pad).
fn boss_top(s: &Session, boss_pad: FeatureId) -> (FeatureId, SubRef) {
    let shape = &s.cx.build.shapes[0];
    let name = FaceName {
        feature: boss_pad,
        role: Role::EndCap,
        element: ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    };
    (
        shape.feature,
        shape.resolve(&SubName::Face(name)).expect("the boss top"),
    )
}

/// The circular edge of the boss at its top.
fn boss_edge(s: &Session) -> (FeatureId, SubRef) {
    let shape = &s.cx.build.shapes[0];
    let e = shape
        .solid
        .edges
        .iter()
        .position(|e| match &e.curve {
            Curve::Circle(c) => (c.center.z - 20.0).abs() < 1e-6 && (c.radius - 14.0).abs() < 1e-6,
            _ => false,
        })
        .expect("the circular edge of the boss");
    (shape.feature, SubRef::Edge(e))
}

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
}

fn hole_centre(s: &Session, hole: FeatureId) -> DVec3 {
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let (_, p) = point_of(s.cx.doc.sketch(h.sketch).unwrap()).unwrap();
    s.cx.sketch_plane(h.sketch).unwrap().point(p, 0.0)
}

// ---- The thread table ----------------------------------------------------------

#[test]
fn m8_bolt_holes_take_their_diameter_and_pitch_from_the_metric_table() {
    let mut s = Session::new();
    let (_, boss, _) = housing(&mut s);
    let base = volume(&s);
    s.click_empty();
    assert!(s.run("hole"));
    let (body, top) = boss_top(&s, boss);
    s.click_sub_at(body, top, DVec3::new(30.0, 40.0, 20.0), false);
    s.set_field("f_hole_threaded", FieldValue::Bool(true));
    // The standard row first says None: the values are typed by hand.
    assert_eq!(choice_index(&s, "f_thread_standard"), 0);
    assert!(row(&s, "f_thread_size").is_none());
    s.set_field(
        "f_thread_standard",
        FieldValue::Choice {
            options: crate::commands::THREAD_STANDARDS,
            selected: 1,
        },
    );
    // The size nearest the 12 mm it had (M12) is filled, with its tap drill.
    assert_eq!(length(&s, "f_thread_diameter"), 12.0);
    assert_eq!(length(&s, "f_thread_pitch"), 1.75);
    assert_eq!(length(&s, "f_hole_diameter"), 10.25);
    let m8 = crate::thread::METRIC_COARSE_NAMES
        .iter()
        .position(|n| *n == "M8")
        .unwrap();
    s.set_field(
        "f_thread_size",
        FieldValue::Choice {
            options: crate::thread::METRIC_COARSE_NAMES,
            selected: m8,
        },
    );
    assert_eq!(length(&s, "f_thread_diameter"), 8.0);
    assert_eq!(length(&s, "f_thread_pitch"), 1.25);
    assert_eq!(length(&s, "f_hole_diameter"), 6.75);
    assert_eq!(choice_index(&s, "f_thread_size"), m8);
    s.set_field("f_hole_depth", mm(12.0));
    s.ok();
    assert_eq!(s.error, None);
    let hole = last(&s);
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!()
    };
    assert_eq!(h.thread.standard, ThreadStandard::MetricCoarse);
    assert_eq!(
        (h.thread.diameter, h.thread.pitch, h.diameter),
        (8.0, 1.25, 6.75)
    );
    let drilled = PI * 3.375 * 3.375 * 12.0;
    assert!(close(volume(&s), base - drilled), "{}", volume(&s));

    // Undo / redo and save / open keep the standard.
    assert!(s.run("undo"));
    assert!(close(volume(&s), base));
    assert!(s.run("redo"));
    let text = s.document_text();
    assert!(text.contains("MetricCoarse"));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    let FeatureKind::Hole(h2) = t.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!()
    };
    assert_eq!(h2.thread, h.thread);
    assert!(close(volume(&t), base - drilled));

    // Redefining shows the size; typing the pitch makes it custom again,
    // and the diameters stay as typed.
    s.activate(hole);
    assert_eq!(choice_index(&s, "f_thread_standard"), 1);
    assert_eq!(choice_index(&s, "f_thread_size"), m8);
    s.set_field("f_thread_pitch", mm(1.0));
    assert_eq!(choice_index(&s, "f_thread_standard"), 0);
    assert!(row(&s, "f_thread_size").is_none());
    assert_eq!(length(&s, "f_thread_diameter"), 8.0);
    assert_eq!(length(&s, "f_hole_diameter"), 6.75);
    s.ok();
    let FeatureKind::Hole(h3) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!()
    };
    assert_eq!(h3.thread.standard, ThreadStandard::Custom);
    assert_eq!(h3.thread.pitch, 1.0);
}

// ---- Concentric to a circular edge ------------------------------------------------

#[test]
fn a_hole_picked_with_a_circular_edge_is_concentric_and_follows_the_boss() {
    let mut s = Session::new();
    let (boss_sketch, boss, dim) = housing(&mut s);
    let base = volume(&s);
    s.click_empty();
    assert!(s.run("hole"));
    let (body, top) = boss_top(&s, boss);
    // The click is off-centre: the edge takes the hole to the boss axis.
    s.click_sub_at(body, top, DVec3::new(38.0, 44.0, 20.0), false);
    let (body, edge) = boss_edge(&s);
    s.click_sub(body, edge, false);
    assert!(matches!(
        row(&s, "f_hole_edge"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Sub(..)),
            ..
        })
    ));
    s.set_field("f_hole_diameter", mm(8.0));
    s.set_field("f_hole_depth", mm(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let hole = last(&s);
    assert!(hole_centre(&s, hole).abs_diff_eq(DVec3::new(30.0, 40.0, 20.0), 1e-9));
    let drilled = PI * 16.0 * 10.0;
    assert!(close(volume(&s), base - drilled));
    // The positioning sketch holds the projected edge and a coincidence.
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!()
    };
    let sk = s.cx.doc.sketch(h.sketch).unwrap();
    assert_eq!(sk.links.len(), 1);
    assert_eq!(sk.constraints.len(), 1);
    let circle = sk.element(sk.links[0].element).unwrap();
    assert_eq!(circle.role, ElementRole::Construction);

    // The boss moves by its dimension: the hole goes with it.
    s.activate(boss_sketch);
    s.edit_constraint(dim);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    s.set_field("f_value", mm(85.0));
    s.ok();
    assert!(s.run("exit_sketch"));
    assert_eq!(s.error, None);
    assert!(
        hole_centre(&s, hole).abs_diff_eq(DVec3::new(85.0, 40.0, 20.0), 1e-6),
        "{}",
        hole_centre(&s, hole)
    );
    assert!(close(volume(&s), base - drilled));

    // Undo / redo and save / open keep it concentric.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(hole_centre(&t, hole).abs_diff_eq(DVec3::new(85.0, 40.0, 20.0), 1e-6));
    t.activate(boss_sketch);
    t.edit_constraint(dim);
    t.set_field("f_value", mm(60.0));
    t.ok();
    assert!(t.run("exit_sketch"));
    assert!(hole_centre(&t, hole).abs_diff_eq(DVec3::new(60.0, 40.0, 20.0), 1e-6));
    assert!(t.run("undo"));
    assert!(hole_centre(&t, hole).abs_diff_eq(DVec3::new(85.0, 40.0, 20.0), 1e-6));

    // Redefining shows the edge; emptying the box keeps the hole where it
    // is, free of the boss.
    s.activate(hole);
    assert!(matches!(
        row(&s, "f_hole_edge"),
        Some(FieldValue::Slot {
            filled: Some(_),
            ..
        })
    ));
    s.set_field(
        "f_hole_edge",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    let sk = s.cx.doc.sketch(h.sketch).unwrap();
    assert!(sk.links.is_empty() && sk.constraints.is_empty());
}

#[test]
fn an_edge_that_is_not_parallel_to_the_face_is_said_in_the_dialog() {
    let mut s = Session::new();
    let (_, boss, _) = housing(&mut s);
    // The circular edge at the foot of the boss lies in the plate's top
    // plane, but a hole on the side of the plate (a flat face normal to x)
    // cannot be concentric to it.
    s.click_empty();
    assert!(s.run("hole"));
    let (body, edge) = boss_edge(&s);
    s.click_sub(body, edge, false);
    let (_, top) = boss_top(&s, boss);
    s.click_sub_at(body, top, DVec3::new(30.0, 40.0, 20.0), false);
    assert_eq!(s.error, None);
    // On its own face it is accepted ...
    assert!(s.dialog().is_some());
    s.cancel();
    // ... and a face normal to it is refused in words.
    assert!(s.run("hole"));
    let shape = &s.cx.build.shapes[0];
    let side_face = shape
        .solid
        .faces
        .iter()
        .position(|f| match &f.surface {
            kangal_kernel::brep::Surface::Plane(p) => p.normal().x.abs() > 0.9,
            _ => false,
        })
        .unwrap();
    let body = shape.feature;
    s.click_sub_at(
        body,
        SubRef::Face(side_face),
        DVec3::new(0.0, 40.0, 6.0),
        false,
    );
    let (body, edge) = boss_edge(&s);
    s.click_sub(body, edge, false);
    s.ok();
    assert_eq!(s.error, Some("err_hole_edge"));
    let _ = boss;
}

// ---- The point definition ---------------------------------------------------------

#[test]
fn double_clicking_the_positioning_point_opens_its_definition() {
    let mut s = Session::new();
    let (_, boss, _) = housing(&mut s);
    s.click_empty();
    assert!(s.run("hole"));
    let (body, top) = boss_top(&s, boss);
    s.click_sub_at(body, top, DVec3::new(60.0, 20.0, 20.0), false);
    s.set_field("f_hole_diameter", mm(8.0));
    s.set_field("f_hole_depth", mm(10.0));
    s.ok();
    let hole = last(&s);
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!()
    };
    // Positioning Sketch, then double-click the point.
    s.activate(hole);
    s.press("f_hole_sketch");
    assert_eq!(s.cx.active_sketch, Some(h.sketch));
    let (point, _) = point_of(s.cx.doc.sketch(h.sketch).unwrap()).unwrap();
    // The origin is no point element: nothing opens.
    s.edit_point(Ref::ORIGIN);
    assert_eq!(s.active_id(), None);
    s.edit_point(Ref::start(point));
    assert_eq!(s.active_id(), Some("point_edit"));
    let plane = s.cx.sketch_plane(h.sketch).unwrap();
    let here = plane.project(DVec3::new(60.0, 20.0, 20.0));
    assert!(close(length(&s, "pc_h"), here.x) && close(length(&s, "pc_v"), here.y));
    s.set_field("pc_h", mm(here.x + 5.0));
    s.set_field("pc_v", mm(here.y - 5.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("exit_sketch"));
    assert_eq!(s.active_id(), Some("hole"));
    s.ok();
    assert!(hole_centre(&s, hole).abs_diff_eq(DVec3::new(65.0, 15.0, 20.0), 1e-9));
    // One undo step for the redefinition: the hole is back where it was.
    assert!(s.run("undo"));
    assert!(hole_centre(&s, hole).abs_diff_eq(DVec3::new(60.0, 20.0, 20.0), 1e-9));
}

// ---- The object of a pattern -----------------------------------------------------

fn bolt_hole(s: &mut Session, boss: FeatureId) -> FeatureId {
    s.click_empty();
    assert!(s.run("hole"));
    let (body, top) = boss_top(s, boss);
    s.click_sub_at(body, top, DVec3::new(30.0, 40.0, 20.0), false);
    let (body, edge) = boss_edge(s);
    s.click_sub(body, edge, false);
    s.set_field("f_hole_diameter", mm(6.0));
    s.set_field("f_hole_depth", mm(10.0));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn objects(s: &Session) -> Vec<FeatureId> {
    match row(s, "f_pat_objects") {
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(id)),
            ..
        }) => vec![id],
        Some(FieldValue::Slot { filled: None, .. }) => vec![],
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_pattern_takes_the_last_solid_feature_as_its_object() {
    let mut s = Session::new();
    let (_, boss, _) = housing(&mut s);
    let hole = bolt_hole(&mut s, boss);
    // Right after the Hole (its OK selected it), then with the box emptied.
    assert!(s.run("user_pattern"));
    assert_eq!(objects(&s), vec![hole]);
    s.cancel();
    for cmd in ["rect_pattern", "circ_pattern", "user_pattern"] {
        // Nothing selected: the last feature, the Hole.
        s.click_empty();
        assert!(s.run(cmd), "{cmd}");
        assert_eq!(objects(&s), vec![hole], "{cmd} with an empty selection");
        s.cancel();
        // Another feature selected: that one.
        s.click(boss, false);
        assert!(s.run(cmd), "{cmd}");
        assert_eq!(objects(&s), vec![boss], "{cmd} with the boss selected");
        s.cancel();
    }
    // Redefining a pattern keeps its own objects.
    s.click_empty();
    let sk = positions_sketch(&mut s, &[v(30.0, 40.0), v(60.0, 40.0)]);
    s.click_empty();
    assert!(s.run("user_pattern"));
    assert_eq!(objects(&s), vec![hole]);
    s.click(sk, false);
    s.ok();
    assert_eq!(s.error, None);
}

/// A sketch of points on the xy plane (construction points).
fn positions_sketch(s: &mut Session, points: &[DVec2]) -> FeatureId {
    let sk = sketch_xy(s);
    for p in points {
        let sketch = s.cx.doc.sketch_mut(sk).unwrap();
        let e = sketch.add(SketchEntity::Point { p: *p });
        sketch.set_role(e, ElementRole::Construction);
    }
    assert!(s.run("exit_sketch"));
    sk
}

// ---- the parked positions sketch ------------------------------------------------------

fn instance_centres(s: &Session, pattern: FeatureId, hole: FeatureId, n: u32) -> Option<DVec3> {
    let wall = FaceName::new(hole, Role::Side, ElementId(1), 0).copied(pattern, n);
    let shape = s.cx.build.shape(pattern)?;
    let SubRef::Face(f) = shape.resolve(&SubName::Face(wall)).ok()? else {
        return None;
    };
    match shape.solid.faces[f].surface {
        kangal_kernel::brep::Surface::Cylinder(c) => Some(c.frame.origin),
        _ => None,
    }
}

#[test]
fn editing_the_positions_sketch_returns_to_the_user_pattern_dialog() {
    let mut s = Session::new();
    let (_, boss, _) = housing(&mut s);
    let hole = bolt_hole(&mut s, boss);
    // Bolt positions: instances 2, 3 and 4.
    let positions = positions_sketch(&mut s, &[v(60.0, 40.0), v(90.0, 40.0), v(30.0, 15.0)]);
    let features = s.cx.doc.state.features.len();
    let depth = s.cx.doc.undo_depth();
    s.click_empty();
    assert!(s.run("user_pattern"));
    assert_eq!(objects(&s), vec![hole]);
    s.click(positions, false);
    // The sketch button is enabled once the positions are set.
    assert_eq!(
        row(&s, "f_up_positions_sketch"),
        Some(FieldValue::Button { enabled: true })
    );
    s.press("f_up_positions_sketch");
    assert_eq!(s.cx.active_sketch, Some(positions));
    assert_eq!(s.active_id(), None);
    assert_eq!(s.parked_id(), Some("user_pattern"));
    assert!(s.dialog().is_none());
    // Move the third point; Finish Sketch brings the dialog back.
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(positions).unwrap();
    sk.elements[2].curve = SketchEntity::Point { p: v(100.0, 20.0) };
    assert!(s.run("exit_sketch"));
    assert_eq!(s.active_id(), Some("user_pattern"));
    assert_eq!(s.parked_id(), None);
    assert_eq!(objects(&s), vec![hole], "the objects stayed");
    assert!(matches!(
        row(&s, "f_up_positions"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(p)),
            ..
        }) if p == positions
    ));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    assert!(matches!(
        s.cx.doc.feature(pattern).unwrap().kind,
        FeatureKind::UserPattern(_)
    ));
    // The pattern follows the moved point: instance 4 is at (100, 20).
    let c = instance_centres(&s, pattern, hole, 4).expect("instance 4");
    assert!(
        (c.x - 100.0).abs() < 1e-6 && (c.y - 20.0).abs() < 1e-6,
        "{c}"
    );
    // OK is one undo step for the sketch edit and the pattern.
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    assert!(s.run("redo"));
    assert!(instance_centres(&s, pattern, hole, 4).is_some());

    // Cancel after the sketch takes the sketch edit back with it.
    let before = s.cx.doc.state.clone();
    s.click_empty();
    s.activate(pattern);
    s.press("f_up_positions_sketch");
    assert_eq!(s.parked_id(), Some("user_pattern"));
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(positions).unwrap();
    sk.elements[0].curve = SketchEntity::Point { p: v(5.0, 5.0) };
    assert!(s.run("exit_sketch"));
    assert_eq!(s.active_id(), Some("user_pattern"));
    s.cancel();
    assert_eq!(s.cx.doc.state, before);
    // Save / open keep the pattern.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(instance_centres(&t, pattern, hole, 4).is_some());
    let _ = SelItem::Feature(pattern);
}
