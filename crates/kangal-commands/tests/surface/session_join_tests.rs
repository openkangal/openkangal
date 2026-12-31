// SPDX-License-Identifier: AGPL-3.0-or-later
//! The operations of Surface Design: Join, Disassemble, Invert
//! Orientation, Translate, Rotate, Symmetry and Scaling, driven through the
//! session like a user. The part is a bottle made of an extruded body, a
//! revolved bottom and a revolved shoulder and neck, joined into one skin with
//! curves on it.

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ElementRole, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::{check_sheet, check_wire};
use kangal_kernel::measure::sheet_properties;
use kangal_kernel::wireframe::length;
use std::f64::consts::{PI, TAU};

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
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()), "{a} vs {b}");
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

/// OK, accepted; the new feature.
#[track_caller]
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

fn hidden(s: &Session, id: FeatureId) -> bool {
    s.cx.doc.feature(id).unwrap().hidden
}

/// The sheet `feature` made, checked.
#[track_caller]
fn sheet(s: &Session, feature: FeatureId) -> &Solid {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(check_sheet(&shape.solid), Ok(()));
    &shape.solid
}

fn area(s: &Session, feature: FeatureId) -> f64 {
    sheet_properties(sheet(s, feature)).unwrap().area
}

fn wire_length(s: &Session, feature: FeatureId) -> f64 {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(check_wire(&shape.solid), Ok(()));
    shape
        .solid
        .edges
        .iter()
        .map(|e| length(&e.curve, e.t0, e.t1))
        .sum()
}

/// A sketch on `plane` holding `curves` and, when given, an Axis line.
fn sketch_of(
    s: &mut Session,
    plane: &str,
    curves: &[SketchEntity],
    axis: Option<(DVec2, DVec2)>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    if let Some((a, b)) = axis {
        let e = sk.add(SketchEntity::Line { a, b });
        sk.set_role(e, ElementRole::Axis);
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

/// The sketch `sketch` revolved about its axis.
fn revolve(s: &mut Session, sketch: FeatureId) -> FeatureId {
    s.click(sketch, false);
    assert!(s.run("gsd_revolve"));
    ok(s)
}

/// The sketch `sketch` extruded `length` along its normal.
fn extrude(s: &mut Session, sketch: FeatureId, length: f64) -> FeatureId {
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(length));
    ok(s)
}

/// The bottle's three surfaces, about the model y axis: the body, a
/// circle of radius 30 on the zx plane extruded 80 up; the bottom, a disc
/// revolved from the axis; the shoulder (a tangent arc), a cone and the
/// neck (radius 10 up to 120), revolved.
struct Bottle {
    body: FeatureId,
    bottom: FeatureId,
    top: FeatureId,
}

fn bottle(s: &mut Session) -> Bottle {
    let circle = sketch_of(
        s,
        "zx plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 30.0,
        }],
        None,
    );
    let body = extrude(s, circle, 80.0);
    let axis = Some((v(0.0, -10.0), v(0.0, 130.0)));
    let base = sketch_of(s, "xy plane", &[line(v(0.0, 0.0), v(30.0, 0.0))], axis);
    let bottom = revolve(s, base);
    let profile = [
        SketchEntity::Arc {
            center: v(20.0, 80.0),
            start: v(30.0, 80.0),
            end: v(20.0, 90.0),
        },
        line(v(20.0, 90.0), v(10.0, 100.0)),
        line(v(10.0, 100.0), v(10.0, 120.0)),
    ];
    let neck = sketch_of(s, "xy plane", &profile, axis);
    let top = revolve(s, neck);
    Bottle { body, bottom, top }
}

/// Joins `elements` (clicked in order) with the default options.
fn join(s: &mut Session, elements: &[FeatureId]) -> FeatureId {
    assert!(s.run("gsd_join"));
    for &e in elements {
        s.click(e, false);
    }
    ok(s)
}

#[test]
fn a_bottle_of_surfaces_joined_with_curves_on_it() {
    let mut s = Session::new();
    let b = bottle(&mut s);
    let parts = area(&s, b.body) + area(&s, b.bottom) + area(&s, b.top);
    // Selection, then command: the three surfaces fill the box.
    s.click(b.body, false);
    s.click(b.bottom, true);
    s.click(b.top, true);
    assert!(s.run("gsd_join"));
    assert!(s.preview.is_some(), "the joined skin is previewed");
    let skin = ok(&mut s);
    assert_eq!(s.cx.doc.feature(skin).unwrap().name, "Join.1");
    let set = id_of(&s, "Geometrical Set.1");
    assert_eq!(s.cx.doc.container_of(skin), Some(set));
    // One skin, its only free edge the neck's rim; the inputs are hidden.
    let joined = sheet(&s, skin);
    assert_eq!(joined.shells.len(), 1);
    near(area(&s, skin), parts);
    let rim: f64 = joined
        .free_edges()
        .iter()
        .map(|&e| {
            let e = &joined.edges[e];
            length(&e.curve, e.t0, e.t1)
        })
        .sum();
    near(rim, TAU * 10.0);
    for f in [b.body, b.bottom, b.top] {
        assert!(hidden(&s, f));
    }
    assert!(!hidden(&s, skin));
    // Curves on it: the circle 40 up, the rim as a boundary, the profile
    // where the yz plane cuts it.
    let zx = id_of(&s, "zx plane");
    assert!(s.run("ref_plane"));
    s.click(zx, false);
    s.set_field("f_pl_offset", FieldValue::Length(40.0));
    let up = ok(&mut s);
    assert!(s.run("gsd_intersection"));
    s.click(skin, false);
    s.click(up, false);
    let ring = ok(&mut s);
    near(wire_length(&s, ring), TAU * 30.0);
    assert!(s.run("gsd_boundary"));
    s.click(skin, false);
    let neck_rim = ok(&mut s);
    near(wire_length(&s, neck_rim), TAU * 10.0);
    let yz = id_of(&s, "yz plane");
    assert!(s.run("gsd_intersection"));
    s.click(skin, false);
    s.click(yz, false);
    let profile = ok(&mut s);
    // Both halves of the section: bottom, wall, shoulder, cone and neck.
    let half = 30.0 + 80.0 + PI / 2.0 * 10.0 + 200f64.sqrt() + 20.0;
    near(wire_length(&s, profile), 2.0 * half);
    // A face of the skin keeps its name while the body changes: the
    // body 10 shorter opens a gap that Join reports, and back.
    s.activate(b.body);
    s.set_field("f_gsd_limit1", FieldValue::Length(70.0));
    s.ok();
    assert_eq!(s.cx.build.error(skin), Some("err_gsd_join_gap"));
    let detail =
        s.cx.build
            .failure(skin)
            .and_then(|f| f.detail)
            .map(|d| d.text(crate::i18n::Lang::En))
            .unwrap();
    assert!(detail.starts_with("10.0"), "{detail}");
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert_eq!(s.cx.build.errors, vec![]);
    near(area(&s, skin), parts);
}

#[test]
fn join_reports_gaps_and_refuses_three_surfaces_on_an_edge() {
    let mut s = Session::new();
    // Three walls standing on one edge along z through the origin.
    let walls: Vec<FeatureId> = [v(10.0, 0.0), v(0.0, 10.0), v(-10.0, 0.0)]
        .into_iter()
        .map(|end| {
            let sk = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), end)], None);
            extrude(&mut s, sk, 20.0)
        })
        .collect();
    // Command, then selection: the dialog waits with an empty box.
    assert!(s.run("gsd_join"));
    assert_eq!(s.error, None);
    assert_eq!(
        s.prompt(),
        "Select the surfaces or curves to join (again takes one out)"
    );
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    s.error = None;
    for &w in &walls {
        s.click(w, false);
    }
    s.ok();
    assert_eq!(s.error, Some("err_gsd_join_manifold"));
    s.error = None;
    // A wall clicked again leaves the box: two walls make a corner.
    s.click(walls[2], false);
    let corner = ok(&mut s);
    near(area(&s, corner), 400.0);
    assert!(!hidden(&s, walls[2]));
    // Tangency checked: the corner is refused.
    s.activate(corner);
    s.set_field("f_gsd_tangency", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_join_tangency"));
    s.error = None;
    s.cancel();
    // A surface and a curve cannot be joined.
    assert!(s.run("gsd_boundary"));
    s.click(walls[1], false);
    let rim = ok(&mut s);
    assert!(s.run("gsd_join"));
    s.click(walls[1], false);
    s.click(rim, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_join_mixed"));
    s.error = None;
    s.cancel();
    // Apart by 5: refused with the gap unless connexity is not checked.
    let far = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(15.0, 0.0), v(25.0, 0.0))],
        None,
    );
    let far = extrude(&mut s, far, 20.0);
    assert!(s.run("gsd_join"));
    s.click(walls[0], false);
    s.click(far, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_join_gap"));
    s.error = None;
    s.set_field("f_gsd_connexity", FieldValue::Bool(false));
    let apart = ok(&mut s);
    assert_eq!(sheet(&s, apart).shells.len(), 2);
}

#[test]
fn two_surfaces_come_apart_at_once() {
    let mut s = Session::new();
    let b = bottle(&mut s);
    let skin = join(&mut s, &[b.body, b.bottom]);
    let count = |s: &Session, f| sheet(s, f).faces.len();
    let faces = count(&s, skin) + count(&s, b.top);
    let whole = area(&s, skin) + area(&s, b.top);
    assert!(s.run("gsd_disassemble"));
    s.click(skin, false);
    s.click(b.top, false);
    ok(&mut s);
    let cells: Vec<FeatureId> = (s.cx.doc.state.features.iter())
        .filter(|f| matches!(f.kind, FeatureKind::Disassemble(_)))
        .map(|f| f.id)
        .collect();
    assert_eq!(cells.len(), faces);
    near(cells.iter().map(|&c| area(&s, c)).sum(), whole);
    assert!(hidden(&s, skin) && hidden(&s, b.top));
}

#[test]
fn disassemble_makes_a_feature_per_piece() {
    let mut s = Session::new();
    let b = bottle(&mut s);
    let skin = join(&mut s, &[b.body, b.bottom, b.top]);
    let faces = sheet(&s, skin).faces.len();
    assert!(s.run("gsd_disassemble"));
    s.click(skin, false);
    // All cells: one feature per face.
    let first = ok(&mut s);
    assert_eq!(s.cx.doc.feature(first).unwrap().name, "Disassemble.1");
    let cells: Vec<FeatureId> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Disassemble(_)))
            .map(|f| f.id)
            .collect();
    assert_eq!(cells.len(), faces);
    let total: f64 = cells.iter().map(|&c| area(&s, c)).sum();
    near(total, area(&s, skin));
    assert!(hidden(&s, skin));
    // One undo step takes them all away.
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert!(!s
        .cx
        .doc
        .state
        .features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::Disassemble(_))));
    assert!(!hidden(&s, skin));
    // Domains only: the skin is one piece.
    assert!(s.run("gsd_disassemble"));
    s.click(skin, false);
    s.set_field("f_gsd_disassemble_mode", choice(1));
    let domain = ok(&mut s);
    near(area(&s, domain), area(&s, skin));
    assert_eq!(
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Disassemble(_)))
            .count(),
        1
    );
}

#[test]
fn invert_orientation_turns_a_surface_over() {
    let mut s = Session::new();
    let sk = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(10.0, 0.0))], None);
    let wall = extrude(&mut s, sk, 20.0);
    let normal = |s: &Session, f: FeatureId| {
        let face = &sheet(s, f).faces[0];
        face.normal(face.surface.project(DVec3::new(5.0, 0.0, 10.0)))
    };
    let before = normal(&s, wall);
    assert!(s.run("gsd_invert"));
    s.click(wall, false);
    let inverse = ok(&mut s);
    assert_eq!(s.cx.doc.feature(inverse).unwrap().name, "Inverse.1");
    assert!(normal(&s, inverse).abs_diff_eq(-before, 1e-12));
    assert!(hidden(&s, wall));
    // A face of the inverse is named in it, so it is picked there.
    let shape = s.cx.build.shape(inverse).unwrap();
    assert_eq!(shape.faces[0].feature, inverse);
}

#[test]
fn invert_orientation_runs_a_curve_the_other_way() {
    // A Join of a line from (0, 0) to (30, 0) and one on to (30, 20):
    // inverted, it starts at (30, 20), runs down to (30, 0), then to the
    // origin; the length stays 50 and each edge keeps its name.
    let mut s = Session::new();
    let a = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(30.0, 0.0))], None);
    let b = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(30.0, 0.0), v(30.0, 20.0))],
        None,
    );
    let joined = join(&mut s, &[a, b]);
    assert!(s.run("gsd_invert"));
    s.click(joined, false);
    let inverse = ok(&mut s);
    assert!(s.error.is_none(), "{:?}", s.error);
    near(wire_length(&s, inverse), 50.0);
    let wire = &s.cx.build.shape(inverse).unwrap().solid;
    assert!(check_wire(wire).is_ok());
    let ends: Vec<(DVec3, DVec3)> = wire
        .edges
        .iter()
        .map(|e| (e.eval(e.t0), e.eval(e.t1)))
        .collect();
    let at = |p: DVec3, x: f64, y: f64| assert!(p.abs_diff_eq(DVec3::new(x, y, 0.0), 1e-9), "{p}");
    at(ends[0].0, 30.0, 20.0);
    at(ends[0].1, 30.0, 0.0);
    at(ends[1].0, 30.0, 0.0);
    at(ends[1].1, 0.0, 0.0);
    let p = |k: usize| wire.vertices[wire.edges[k].start];
    at(p(0), 30.0, 20.0);
    // Each edge is named, the two apart.
    let lone = &s.cx.build.shape(inverse).unwrap().lone;
    let named = |k: usize| {
        lone.iter()
            .find(|(r, _)| *r == SubRef::Edge(k))
            .map(|n| n.1)
    };
    assert!(named(0).is_some() && named(1).is_some() && named(0) != named(1));
}

#[test]
fn translate_rotate_symmetry_and_scaling_move_a_surface_into_a_new_feature() {
    let mut s = Session::new();
    let sk = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(0.0, 0.0), v(0.0, 30.0)),
            line(v(0.0, 30.0), v(40.0, 30.0)),
        ],
        None,
    );
    let wall = extrude(&mut s, sk, 20.0);
    let a0 = area(&s, wall);
    let bounds = |s: &Session, f: FeatureId| {
        let (min, max) = crate::body::bounds(&s.cx.build.shape(f).unwrap().solid).unwrap();
        (min, max)
    };
    // Translate 10 along the xy plane's normal.
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_translate"));
    s.click(wall, false);
    s.click(xy, false);
    s.set_field("f_tr_distance", FieldValue::Length(10.0));
    let moved = ok(&mut s);
    assert_eq!(s.cx.doc.feature(moved).unwrap().name, "Translat.1");
    assert!(!hidden(&s, wall), "the initial element stays shown");
    near(area(&s, moved), a0);
    near(bounds(&s, moved).0.z, 10.0);
    // Rotate the moved wall a half turn about its vertical edge at the
    // origin (an edge clicked on the surface).
    let solid = &s.cx.build.shape(moved).unwrap().solid;
    let edge = solid
        .edges
        .iter()
        .position(|e| {
            let (a, b) = (e.eval(e.t0), e.eval(e.t1));
            a.x.abs() < 1e-9 && a.y.abs() < 1e-9 && b.x.abs() < 1e-9 && b.y.abs() < 1e-9
        })
        .unwrap();
    assert!(s.run("gsd_rotate"));
    s.click(moved, false);
    s.click_sub(moved, SubRef::Edge(edge), false);
    s.set_field("f_rot_angle", FieldValue::Angle(PI));
    let turned = ok(&mut s);
    near(bounds(&s, turned).1.y, 0.0);
    near(bounds(&s, turned).0.y, -30.0);
    // Symmetry in the yz plane.
    let yz = id_of(&s, "yz plane");
    assert!(s.run("gsd_symmetry"));
    s.click(turned, false);
    s.click(yz, false);
    let mirrored = ok(&mut s);
    near(bounds(&s, mirrored).1.x, 40.0);
    assert_eq!(check_sheet(sheet(&s, mirrored)), Ok(()));
    // Scaling by 2 from the origin point of a reference point.
    s.click_empty();
    assert!(s.run("ref_point"));
    let origin = ok(&mut s);
    assert!(s.run("gsd_scaling"));
    s.click(mirrored, false);
    s.click(origin, false);
    s.set_field("f_scale_ratio", FieldValue::Number(2.0));
    let scaled = ok(&mut s);
    near(area(&s, scaled), 4.0 * a0);
    // The chain follows the wall: the wall 10 higher, the scaled copy 20.
    s.activate(wall);
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.cx.build.errors, vec![]);
    near(area(&s, scaled), 4.0 * area(&s, wall));
    // A curve moves too.
    assert!(s.run("gsd_boundary"));
    s.click(wall, false);
    let rim = ok(&mut s);
    let rim_length = wire_length(&s, rim);
    assert!(s.run("gsd_translate"));
    s.click(rim, false);
    s.set_field("f_tr_mode", choice(2));
    s.set_field("f_tr_x", FieldValue::Length(100.0));
    let copy = ok(&mut s);
    near(wire_length(&s, copy), rim_length);
    near(bounds(&s, copy).0.x, 100.0);
}

/// A whole part: the bottle joined, a piece of it,
/// S4: two walls a hundredth apart are refused by Join and sewn by Healing
/// into one surface of their whole length; a curve is refused.
#[test]
fn healing_sews_walls_a_hundredth_apart() {
    let mut s = Session::new();
    let a = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(10.0, 0.0))], None);
    let a = extrude(&mut s, a, 5.0);
    let b = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(10.01, 0.0), v(30.0, 0.0))],
        None,
    );
    let b = extrude(&mut s, b, 5.0);
    assert!(s.run("gsd_join"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_merge", FieldValue::Length(0.02));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_join_inexact"));
    s.error = None;
    s.cancel();
    assert!(s.run("gsd_healing"));
    s.click(a, false);
    s.click(b, false);
    s.ok();
    assert_eq!(
        s.error,
        Some("err_gsd_join_gap"),
        "0.001 does not reach: the walls are not connected"
    );
    s.error = None;
    s.set_field("f_gsd_merge", FieldValue::Length(0.02));
    let healed = ok(&mut s);
    assert_eq!(s.cx.doc.feature(healed).unwrap().name, "Healing.1");
    assert_eq!(sheet(&s, healed).shells.len(), 1);
    near(area(&s, healed), 150.0);
    assert!(hidden(&s, a) && hidden(&s, b));
    // Saved and opened, it is the same.
    let json = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&json, None));
    near(area(&t, healed), 150.0);
}

/// its inverse and every motion of it.
/// Two walls in one plane, side by side: 10 and 20 long, 5 high.
fn two_walls(s: &mut Session) -> (FeatureId, FeatureId) {
    let a = sketch_of(s, "xy plane", &[line(v(0.0, 0.0), v(10.0, 0.0))], None);
    let a = extrude(s, a, 5.0);
    let b = sketch_of(s, "xy plane", &[line(v(10.0, 0.0), v(30.0, 0.0))], None);
    let b = extrude(s, b, 5.0);
    (a, b)
}

/// Simplify the result: two coplanar walls joined make one face with four
/// edges, named after the first wall; without it, two faces.
#[test]
fn join_simplify_merges_coplanar_faces() {
    let mut s = Session::new();
    let (a, b) = two_walls(&mut s);
    let plain = join(&mut s, &[a, b]);
    assert_eq!(sheet(&s, plain).faces.len(), 2);
    assert!(s.run("gsd_join"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_simplify", FieldValue::Bool(true));
    let simple = ok(&mut s);
    let solid = sheet(&s, simple);
    assert_eq!(solid.faces.len(), 1);
    assert_eq!(solid.edges.len(), 4);
    near(area(&s, simple), 150.0);
    let shape = s.cx.build.shape(simple).unwrap();
    assert_eq!(shape.faces.len(), 1);
    // Saved and opened, it stays simplified.
    let json = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&json, None));
    assert_eq!(sheet(&t, simple).faces.len(), 1);
}

/// Add Mode only adds to the list, Remove Mode only takes out (list
/// editing); the standard mode does both.
#[test]
fn join_list_modes_add_and_remove() {
    let mut s = Session::new();
    let (a, b) = two_walls(&mut s);
    assert!(s.run("gsd_join"));
    let held = |s: &Session| {
        s.dialog().unwrap_or_default().iter().any(|f| {
            f.key == "f_gsd_join_elements"
                && matches!(
                    f.value,
                    FieldValue::Slot {
                        filled: Some(_),
                        ..
                    }
                )
        })
    };
    s.set_field("f_gsd_list_mode", choice(1));
    s.click(a, false);
    s.click(a, false);
    assert!(held(&s), "Add Mode keeps a listed element");
    s.set_field("f_gsd_list_mode", choice(2));
    s.click(b, false);
    s.click(a, false);
    assert!(!held(&s), "Remove Mode took a out and did not add b");
    s.set_field("f_gsd_list_mode", choice(0));
    s.click(a, false);
    s.click(b, false);
    let joined = ok(&mut s);
    assert_eq!(sheet(&s, joined).faces.len(), 2);
}

/// The part: a simplified Join of two coplanar walls, a curve split by a point,
/// two curves trimmed by each other and a curve inverted.
fn n4_part() -> Session {
    let mut s = Session::new();
    let (a, b) = two_walls(&mut s);
    assert!(s.run("gsd_join"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_simplify", FieldValue::Bool(true));
    ok(&mut s);
    let first = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(0.0, 20.0), v(30.0, 20.0))],
        None,
    );
    let second = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(10.0, 10.0), v(10.0, 40.0))],
        None,
    );
    let point = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Point { p: v(20.0, 20.0) }],
        None,
    );
    assert!(s.run("gsd_split"));
    s.click(first, false);
    s.click(point, false);
    ok(&mut s);
    assert!(s.run("gsd_trim"));
    s.click(first, false);
    s.click(second, false);
    let trim = ok(&mut s);
    assert!(s.run("gsd_invert"));
    s.click(trim, false);
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    s.cx.doc.state.name = "operation follow-ups".into();
    s
}

#[test]
fn a_saved_part_keeps_its_operation_follow_ups() {
    let t = n4_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert_eq!(sheet(&s, id_of(&s, "Join.1")).faces.len(), 1);
    near(wire_length(&s, id_of(&s, "Split.1")), 20.0);
    near(wire_length(&s, id_of(&s, "Trim.1")), 20.0);
    near(wire_length(&s, id_of(&s, "Inverse.1")), 20.0);
}

/// The part of N4b: two walls a hundredth apart healed into one, then
/// split by two walls across it, keeping the strip between them.
fn n4b_part() -> Session {
    let mut s = Session::new();
    let a = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(10.0, 0.0))], None);
    let a = extrude(&mut s, a, 5.0);
    let b = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(10.01, 0.0), v(30.0, 0.0))],
        None,
    );
    let b = extrude(&mut s, b, 5.0);
    assert!(s.run("gsd_healing"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_merge", FieldValue::Length(0.02));
    let healed = ok(&mut s);
    let cut = |s: &mut Session, x: f64| {
        let k = sketch_of(s, "xy plane", &[line(v(x, -10.0), v(x, 10.0))], None);
        extrude(s, k, 20.0)
    };
    let (first, second) = (cut(&mut s, 5.0), cut(&mut s, 20.0));
    assert!(s.run("gsd_split"));
    s.click(healed, false);
    s.click(first, false);
    s.click(second, false);
    s.set_field("f_gsd_split_other", FieldValue::Bool(true));
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    s.cx.doc.state.name = "healing and split list".into();
    s
}

#[test]
fn a_saved_part_keeps_its_healing_and_split_list() {
    let t = n4b_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    near(area(&s, id_of(&s, "Healing.1")), 150.0);
    near(area(&s, id_of(&s, "Split.1")), 75.0);
}

fn whole_part() -> Session {
    let mut s = Session::new();
    let b = bottle(&mut s);
    let skin = join(&mut s, &[b.body, b.bottom, b.top]);
    assert!(s.run("gsd_disassemble"));
    s.click(skin, false);
    s.set_field("f_gsd_disassemble_mode", choice(1));
    ok(&mut s);
    assert!(s.run("gsd_invert"));
    s.click(skin, false);
    ok(&mut s);
    let xy = id_of(&s, "xy plane");
    let yz = id_of(&s, "yz plane");
    assert!(s.run("gsd_translate"));
    s.click(skin, false);
    s.click(xy, false);
    s.set_field("f_tr_distance", FieldValue::Length(150.0));
    let moved = ok(&mut s);
    assert!(s.run("gsd_symmetry"));
    s.click(moved, false);
    s.click(yz, false);
    // The mirrored element hidden.
    s.set_field("f_gsd_hide_initial", FieldValue::Bool(true));
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

#[test]
fn a_transformation_of_several_elements_makes_one_feature_per_element() {
    let mut s = Session::new();
    let b = bottle(&mut s);
    let xy = id_of(&s, "xy plane");
    let count = |s: &Session| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Moved(_)))
            .count()
    };
    // Picked in the dialog: two surfaces, then the plane goes on to the
    // direction box; a second click on a listed surface takes it out.
    assert!(s.run("gsd_translate"));
    s.click(b.body, false);
    s.click(b.bottom, false);
    s.click(b.top, false);
    s.click(b.top, false);
    s.click(xy, false);
    s.set_field("f_tr_distance", FieldValue::Length(10.0));
    // Hide initial element: the elements are hidden on OK.
    assert!(s
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_gsd_hide_initial" && f.value == FieldValue::Bool(false)));
    s.set_field("f_gsd_hide_initial", FieldValue::Bool(true));
    let first = ok(&mut s);
    assert_eq!(count(&s), 2);
    assert_eq!(s.cx.doc.feature(first).unwrap().name, "Translat.1");
    near(area(&s, first), area(&s, b.body));
    let second = id_of(&s, "Translat.2");
    assert!(hidden(&s, b.body) && hidden(&s, b.bottom) && !hidden(&s, b.top));
    near(area(&s, second), area(&s, b.bottom));
    // One undo step takes both away.
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert_eq!(count(&s), 0);
    assert!(!hidden(&s, b.body) && !hidden(&s, b.bottom));
    // Preselected: the three surfaces fill the element list.
    s.click(b.body, false);
    s.click(b.bottom, true);
    s.click(b.top, true);
    assert!(s.run("gsd_symmetry"));
    s.click(xy, false);
    ok(&mut s);
    assert_eq!(count(&s), 3);
    assert_eq!(s.cx.build.errors, vec![]);
}

#[test]
fn operations_round_trip_through_undo_redo_save_open_and_redefinition() {
    let mut s = whole_part();
    let skin = id_of(&s, "Join.1");
    let a = area(&s, skin);
    let text = s.cx.doc.to_json();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    near(area(&t, id_of(&t, "Join.1")), a);
    near(area(&t, id_of(&t, "Symmetry.1")), a);
    // Redefinition: the merging distance and the checks come back.
    s.activate(skin);
    assert_eq!(s.active_id(), Some("gsd_join"));
    assert!(matches!(
        s.dialog()
            .unwrap()
            .into_iter()
            .find(|f| f.key == "f_gsd_merge")
            .unwrap()
            .value,
        FieldValue::Length(d) if (d - 0.001).abs() < 1e-12
    ));
    s.set_field("f_gsd_merge", FieldValue::Length(0.5));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_join_distance"));
    s.error = None;
    s.set_field("f_gsd_merge", FieldValue::Length(0.01));
    s.ok();
    assert_eq!(s.error, None);
    // Undo and redo the redefinition, then the whole Translate.
    assert!(s.cx.doc.undo());
    s.rebuild();
    let FeatureKind::Join(j) = &s.cx.doc.feature(skin).unwrap().kind else {
        panic!()
    };
    near(j.distance, 0.001);
    assert!(s.cx.doc.redo());
    s.rebuild();
    let FeatureKind::Join(j) = &s.cx.doc.feature(skin).unwrap().kind else {
        panic!()
    };
    near(j.distance, 0.01);
    // A deleted input breaks the join with the usual diagnosis.
    let body = id_of(&s, "Extrude.1");
    s.cx.doc.delete_with(body, false);
    s.rebuild();
    assert_eq!(s.cx.build.error(skin), Some("err_ref_missing"));
}

#[test]
fn a_saved_part_keeps_its_operations() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state.features, t.cx.doc.state.features);
    let a = area(&s, id_of(&s, "Join.1"));
    near(area(&s, id_of(&s, "Disassemble.1")), a);
    near(area(&s, id_of(&s, "Inverse.1")), a);
    near(area(&s, id_of(&s, "Symmetry.1")), a);
}

#[test]
fn join_and_translate_take_sketches_and_their_points_as_curves() {
    // A sketch is taken as a curve (or points) in Join and the
    // transformations too.
    let mut s = Session::new();
    let a = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(30.0, 0.0))], None);
    let b = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(30.0, 0.0), v(30.0, 20.0))],
        None,
    );
    let joined = join(&mut s, &[a, b]);
    assert_eq!(s.cx.doc.feature(joined).unwrap().name, "Join.1");
    near(wire_length(&s, joined), 50.0);
    assert!(hidden(&s, a) && hidden(&s, b));
    // A sketch of one point, translated 10 along the xy plane's normal:
    // a point.
    let dot = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Point { p: v(5.0, 6.0) }],
        None,
    );
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_translate"));
    s.click(dot, false);
    s.click(xy, false);
    s.set_field("f_tr_distance", FieldValue::Length(10.0));
    let moved = ok(&mut s);
    let shape = s.cx.build.shape(moved).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Point));
    let p = shape.solid.vertices[0];
    assert!(p.abs_diff_eq(DVec3::new(5.0, 6.0, 10.0), 1e-9), "{p}");
    // The sketch line translated: a curve of the same length.
    assert!(s.run("gsd_translate"));
    s.click(b, false);
    s.click(xy, false);
    s.set_field("f_tr_distance", FieldValue::Length(5.0));
    let line_moved = ok(&mut s);
    near(wire_length(&s, line_moved), 20.0);
    assert_eq!(s.cx.build.errors, vec![]);
}

/// Two quarters of a tube of radius 10: one face with Curved faces too, two
/// without.
#[test]
fn join_simplify_merges_the_parts_of_a_tube() {
    let mut s = Session::new();
    let arc = |from: DVec2, to: DVec2| SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: from,
        end: to,
    };
    let (a, b, c) = (v(10.0, 0.0), v(0.0, 10.0), v(-10.0, 0.0));
    let parts = [arc(a, b), arc(b, c)].map(|e| {
        let sketch = sketch_of(&mut s, "xy plane", &[e], None);
        extrude(&mut s, sketch, 20.0)
    });
    assert!(s.run("gsd_join"));
    for p in parts {
        s.click(p, false);
    }
    s.set_field("f_gsd_simplify", FieldValue::Bool(true));
    let half = ok(&mut s);
    assert_eq!(sheet(&s, half).faces.len(), 1);
    near(area(&s, half), 200.0 * PI);
    s.activate(half);
    s.set_field("f_gsd_simplify_curved", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(sheet(&s, half).faces.len(), 2);
}
