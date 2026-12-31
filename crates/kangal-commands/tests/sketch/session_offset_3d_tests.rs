// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offset of 3D edges in the Sketcher: an edge of the solid picked in the
//! Offset dialog is projected (a construction element linked to the edge, as
//! Project 3D Elements makes it) and offset with the same propagation modes as
//! sketch elements. The part: the shell of a gearbox housing, a box whose
//! top-face sketch offsets the face's edges inwards by a Wall parameter and is
//! pocketed Height - Wall deep.

use super::modify_tests::{rectangle, solved};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementRole, LinkKind, Sketch, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::curve::Curve;
use kangal_solve::Status;

const EPS: f64 = 1e-9;
const NONE: usize = 0;
const POINT: usize = 2;

fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn param(s: &mut Session, name: &str, value: &str) {
    s.add_parameter(crate::params::ParamKind::Length, Some(name), Some(value))
        .unwrap();
}

/// The dimension of the active sketch whose value is `value`.
fn dimension(s: &Session, value: f64) -> crate::sketch::ConstraintId {
    sketch_of(s)
        .constraints
        .iter()
        .find(|c| c.kind.value().is_some_and(|v| (v - value).abs() < 1e-9))
        .unwrap_or_else(|| panic!("no dimension {value}"))
        .id
}

fn link_dimension(s: &mut Session, value: f64, formula: &str) {
    let c = dimension(s, value);
    s.edit_constraint(c);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    s.set_field_formula("f_value", formula).unwrap();
    s.ok();
    assert_eq!(s.error, None);
}

fn sketch_of(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn volume(s: &Session, f: FeatureId) -> f64 {
    s.cx.build.shape(f).unwrap().mesh.volume()
}

/// The box Length x Width x Height from the origin, by parameters (both sides
/// of the rectangle and the pad's length linked).
fn housing_box() -> (Session, FeatureId) {
    let mut s = Session::new();
    param(&mut s, "Length", "180");
    param(&mut s, "Width", "120");
    param(&mut s, "Height", "80");
    param(&mut s, "Wall", "6");
    let xy =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "xy plane")
            .unwrap()
            .id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    rectangle(&mut s, 180.0, 120.0);
    link_dimension(&mut s, 180.0, "Length");
    link_dimension(&mut s, 120.0, "Width");
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field_formula("f_length", "Height").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    assert!((volume(&s, pad) - 180.0 * 120.0 * 80.0).abs() < 1e-3);
    (s, pad)
}

/// The face of `pad`'s solid with outward normal +z at height `z`.
fn top_face(s: &Session, pad: FeatureId, z: f64) -> SubRef {
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let f = solid
        .faces
        .iter()
        .position(|f| {
            f.plane().is_some_and(|pl| {
                pl.normal().abs_diff_eq(DVec3::Z, EPS) && (pl.origin.z - z).abs() < EPS
            })
        })
        .expect("the top face");
    SubRef::Face(f)
}

/// The straight edge of `f`'s solid from `a` to `b` (either way).
fn edge(s: &Session, f: FeatureId, a: DVec3, b: DVec3) -> SubRef {
    let solid = &s.cx.build.shape(f).unwrap().solid;
    let e = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            matches!(e.curve, Curve::Line(_))
                && ((p.abs_diff_eq(a, 1e-7) && q.abs_diff_eq(b, 1e-7))
                    || (p.abs_diff_eq(b, 1e-7) && q.abs_diff_eq(a, 1e-7)))
        })
        .unwrap_or_else(|| panic!("no edge {a} {b}"));
    SubRef::Edge(e)
}

fn top_sketch(s: &mut Session, pad: FeatureId) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let top = top_face(s, pad, 80.0);
    s.click_sub(pad, top, false);
    s.cx.active_sketch.expect("in the Sketcher")
}

fn choose_propagation(s: &mut Session, selected: usize) {
    let FieldValue::Choice { options, .. } = s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "f_propagation")
        .unwrap()
        .value
    else {
        panic!("no propagation row");
    };
    s.set_field("f_propagation", FieldValue::Choice { options, selected });
}

fn count(s: &Session) -> usize {
    match s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "f_count")
        .unwrap()
        .value
    {
        FieldValue::Count(n) => n,
        other => panic!("{other:?}"),
    }
}

/// The sketch point of the model point `p` (the sketch's plane).
fn at(s: &Session, p: DVec3) -> DVec2 {
    s.cx.sketch_plane(s.cx.active_sketch.unwrap())
        .unwrap()
        .project(p)
}

fn lines(sk: &Sketch, role: ElementRole) -> Vec<(DVec2, DVec2)> {
    sk.elements
        .iter()
        .filter(|e| e.role == role)
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, b } => Some((a, b)),
            _ => None,
        })
        .collect()
}

/// The bounds of the model points of `lines` on the sketch plane, in model
/// x and y.
fn model_bounds(s: &Session, l: &[(DVec2, DVec2)]) -> (DVec3, DVec3) {
    let plane = s.cx.sketch_plane(s.cx.active_sketch.unwrap()).unwrap();
    let pts: Vec<DVec3> = l
        .iter()
        .flat_map(|(a, b)| [plane.point(*a, 0.0), plane.point(*b, 0.0)])
        .collect();
    let min = pts.iter().fold(DVec3::splat(f64::MAX), |m, p| m.min(*p));
    let max = pts.iter().fold(DVec3::splat(f64::MIN), |m, p| m.max(*p));
    (min, max)
}

#[test]
fn an_edge_of_the_support_face_is_offset_along_the_face_loop() {
    let (mut s, pad) = housing_box();
    let sk = top_sketch(&mut s, pad);
    assert!(s.run("offset"));
    choose_propagation(&mut s, POINT);
    // The front edge of the top face.
    let front = edge(&s, pad, p3(0.0, 0.0, 80.0), p3(180.0, 0.0, 80.0));
    s.click_sub(pad, front, false);
    assert_eq!(count(&s), 1, "the edge is in the box");
    s.set_field("f_distance", FieldValue::Length(6.0));
    // The side: a click inside the face.
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    // The preview is the whole inner loop.
    assert_eq!(s.rubber().len(), 4);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let sketch = s.cx.doc.sketch(sk).unwrap();
    // Four projections, construction, linked to the face's edges.
    let projected = lines(sketch, ElementRole::Construction);
    assert_eq!(projected.len(), 4);
    assert_eq!(sketch.links.len(), 4);
    assert!(sketch.links.iter().all(|l| l.kind == LinkKind::Projection));
    // Four standard copies, 6 inside, closed.
    let copies = lines(sketch, ElementRole::Standard);
    assert_eq!(copies.len(), 4, "{copies:?}");
    let (min, max) = model_bounds(&s, &copies);
    assert!(
        min.abs_diff_eq(p3(6.0, 6.0, 80.0), 1e-7) && max.abs_diff_eq(p3(174.0, 114.0, 80.0), 1e-7),
        "{min} {max}"
    );
    let offsets: Vec<_> = sketch
        .constraints
        .iter()
        .filter(|c| matches!(&c.kind, ConstraintKind::Offset { links, value } if links.len() == 4 && (*value - 6.0).abs() < 1e-9))
        .collect();
    assert_eq!(offsets.len(), 1);
    // Fully defined by the edges and the one offset value.
    assert_eq!(solved(&s), (Status::Iso, 0));
    let summary = crate::commands::summarize(sketch);
    assert_eq!((summary.closed_profiles, summary.open_ends), (1, 0));
    // One undo step takes copies and projections.
    s.run("undo");
    assert!(s.cx.doc.sketch(sk).unwrap().elements.is_empty());
    s.run("redo");
    assert_eq!(s.cx.doc.sketch(sk).unwrap().elements.len(), 8);
}

#[test]
fn further_edges_clicked_join_the_box_and_a_click_beside_sets_the_side() {
    let (mut s, pad) = housing_box();
    top_sketch(&mut s, pad);
    assert!(s.run("offset"));
    let front = edge(&s, pad, p3(0.0, 0.0, 80.0), p3(180.0, 0.0, 80.0));
    let right = edge(&s, pad, p3(180.0, 0.0, 80.0), p3(180.0, 120.0, 80.0));
    s.click_sub(pad, front, false);
    s.set_field("f_distance", FieldValue::Length(6.0));
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    // The next edge clicked is added, not taken as the side.
    s.click_sub(pad, right, false);
    assert_eq!(count(&s), 2);
    // No propagation: the two picked edges, one chain with its corner.
    assert_eq!(s.rubber().len(), 2);
    // Clicked again, it leaves the box.
    s.click_sub(pad, right, false);
    assert_eq!(count(&s), 1);
    s.click_sub(pad, right, false);
    s.ok();
    assert_eq!(s.error, None);
    let sketch = sketch_of(&s);
    let copies = lines(sketch, ElementRole::Standard);
    assert_eq!(copies.len(), 2);
    assert_eq!(lines(sketch, ElementRole::Construction).len(), 2);
    let (min, max) = model_bounds(&s, &copies);
    assert!(
        min.abs_diff_eq(p3(0.0, 6.0, 80.0), 1e-7) && max.abs_diff_eq(p3(174.0, 120.0, 80.0), 1e-7),
        "{min} {max}"
    );
}

#[test]
fn without_propagation_only_the_picked_edge_is_offset() {
    let (mut s, pad) = housing_box();
    top_sketch(&mut s, pad);
    assert!(s.run("offset"));
    choose_propagation(&mut s, NONE);
    let front = edge(&s, pad, p3(0.0, 0.0, 80.0), p3(180.0, 0.0, 80.0));
    s.click_sub(pad, front, false);
    s.set_field("f_distance", FieldValue::Length(6.0));
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    s.ok();
    let copies = lines(sketch_of(&s), ElementRole::Standard);
    assert_eq!(copies.len(), 1);
    let (min, max) = model_bounds(&s, &copies);
    assert!(
        min.abs_diff_eq(p3(0.0, 6.0, 80.0), 1e-7) && max.abs_diff_eq(p3(180.0, 6.0, 80.0), 1e-7),
        "{min} {max}"
    );
}

#[test]
fn an_edge_already_projected_is_not_projected_twice() {
    let (mut s, pad) = housing_box();
    top_sketch(&mut s, pad);
    assert!(s.run("project_3d"));
    let front = edge(&s, pad, p3(0.0, 0.0, 80.0), p3(180.0, 0.0, 80.0));
    s.click_sub(pad, front, false);
    s.ok();
    assert_eq!(sketch_of(&s).links.len(), 1);
    assert!(s.run("offset"));
    choose_propagation(&mut s, POINT);
    s.click_sub(pad, front, false);
    s.set_field("f_distance", FieldValue::Length(6.0));
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    let sketch = sketch_of(&s);
    // The existing projection is used; three more are made.
    assert_eq!(sketch.links.len(), 4);
    assert_eq!(sketch.elements.len(), 8);
}

/// The shell: the top face's edges offset inwards by Wall, pocketed Height -
/// Wall deep; Wall and Length then change, and the walls follow.
#[test]
fn the_housing_shell_follows_wall_and_length() {
    let (mut s, pad) = housing_box();
    let sk = top_sketch(&mut s, pad);
    assert!(s.run("offset"));
    choose_propagation(&mut s, POINT);
    let front = edge(&s, pad, p3(0.0, 0.0, 80.0), p3(180.0, 0.0, 80.0));
    s.click_sub(pad, front, false);
    s.set_field("f_distance", FieldValue::Length(6.0));
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    // The offset linked to Wall by its dimension.
    let offset = sketch_of(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Offset { .. }))
        .unwrap()
        .id;
    s.edit_constraint(offset);
    s.set_field_formula("f_value", "Wall").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field_formula("f_length", "Height - Wall").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let pocket = s.cx.doc.state.features.last().unwrap().id;
    let shell =
        |l: f64, w: f64, h: f64, t: f64| l * w * h - (l - 2.0 * t) * (w - 2.0 * t) * (h - t);
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6 * b;
    assert!(
        close(volume(&s, pocket), shell(180.0, 120.0, 80.0, 6.0)),
        "{}",
        volume(&s, pocket)
    );
    assert_eq!(
        kangal_kernel::check_solid(&s.cx.build.shape(pocket).unwrap().solid),
        Ok(())
    );

    let wall = s.resolve_param("Wall").unwrap();
    s.set_parameter(&wall, "8").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(
        close(volume(&s, pocket), shell(180.0, 120.0, 80.0, 8.0)),
        "{}",
        volume(&s, pocket)
    );
    let length = s.resolve_param("Length").unwrap();
    s.set_parameter(&length, "200").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(
        close(volume(&s, pocket), shell(200.0, 120.0, 80.0, 8.0)),
        "{}",
        volume(&s, pocket)
    );

    // Undo, save and open keep it.
    s.run("undo");
    assert!(close(volume(&s, pocket), shell(180.0, 120.0, 80.0, 8.0)));
    s.run("redo");
    let mut back = Session::new();
    assert!(back.opened(&s.document_text(), None));
    assert!(close(volume(&back, pocket), shell(200.0, 120.0, 80.0, 8.0)));
    assert!(back.cx.doc.sketch(sk).unwrap().links.len() == 4);
}

fn has_hint(s: &Session) -> bool {
    s.dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_profile_hint")
}

/// Another way, the face projected as standard elements and its projection
/// offset inwards, gives two nested loops and a Pocket cuts the ring between
/// them ; the Pocket dialog says so. Offset of the edges
/// themselves makes the projection construction: no hint, and the pocket takes
/// the inner loop.
#[test]
fn pocket_hints_at_projected_loops_around_the_offset() {
    let (mut s, pad) = housing_box();
    top_sketch(&mut s, pad);
    assert!(s.run("project_3d"));
    let top = top_face(&s, pad, 80.0);
    s.click_sub(pad, top, false);
    s.ok();
    let projected = sketch_of(&s).elements[0].id;
    s.click_element(projected, false);
    assert!(s.run("offset"));
    choose_propagation(&mut s, POINT);
    s.set_field("f_distance", FieldValue::Length(6.0));
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    assert!(has_hint(&s), "nested loops with projected elements");
    assert!(s.field_text("f_profile_hint").contains("construction"));
    s.cancel();

    let (mut s, pad) = housing_box();
    top_sketch(&mut s, pad);
    assert!(s.run("offset"));
    choose_propagation(&mut s, POINT);
    let front = edge(&s, pad, p3(0.0, 0.0, 80.0), p3(180.0, 0.0, 80.0));
    s.click_sub(pad, front, false);
    s.set_field("f_distance", FieldValue::Length(6.0));
    s.point(at(&s, p3(90.0, 60.0, 80.0)), 0.0);
    s.ok();
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    assert!(!has_hint(&s));
}
