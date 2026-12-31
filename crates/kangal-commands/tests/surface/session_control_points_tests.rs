// SPDX-License-Identifier: AGPL-3.0-or-later
//! Control Points: rows and boxes of points, held joints, how far the shape
//! moved, steps and the half of a shape (docs/design/freeform-core.md §12).

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::freeform::{ControlPoints, CpBox, CpMode};
use crate::session::Session;
use crate::steps::*;
use glam::{DVec2, DVec3};
use kangal_kernel::surface::Surface;

/// A flat skin over x from `x0` to `x0 + 60` and z from 0 to 50, rebuilt to 7
/// by 6 points.
fn skin(s: &mut Session, x0: f64) -> FeatureId {
    let line = run_of_lines(&[v(x0, 0.0), v(x0 + 60.0, 0.0)]);
    let flat = wall(s, "xy plane", &line, 50.0);
    s.click_empty();
    assert!(s.run("ff_rebuild"));
    s.click(flat, false);
    s.set_field("f_ff_count_u", whole_number(7));
    s.set_field("f_ff_count_v", whole_number(6));
    ok(s)
}

fn points(s: &Session, f: FeatureId) -> ControlPoints {
    match &s.cx.doc.feature(f).unwrap().kind {
        FeatureKind::ControlPoints(x) => x.clone(),
        other => panic!("{other:?}"),
    }
}

/// The handle nearest `p`.
fn at(s: &Session, p: DVec3) -> usize {
    let handles = s.overlay().handles;
    let near = |a: &&DVec3, b: &&DVec3| a.distance(p).total_cmp(&b.distance(p));
    let found = handles.iter().min_by(near).copied().unwrap();
    handles.iter().position(|h| *h == found).unwrap()
}

#[test]
fn a_row_goes_together_by_drags_and_steps() {
    let mut s = Session::new();
    let flat = skin(&mut s, 0.0);
    assert!(s.run("ff_control_points"));
    s.click(flat, false);
    let middle = at(&s, p3(30.0, 0.0, 25.0));
    s.set_field("f_ff_cp_pick", choice(2));
    s.click_handle(middle);
    assert!(s.overlay().points.len() >= 6, "a whole row is marked");
    s.drag_handle(middle, DVec3::Y * 2.0);
    for _ in 0..10 {
        assert!(s.step_handle(p3(0.1, 0.9, 0.2)));
    }
    s.set_field("f_ff_cp_show_moved", FieldValue::Bool(true));
    let picture = s.overlay();
    assert!(!picture.shaded.is_empty() && picture.legend.is_some());
    let made = ok(&mut s);
    let kept = points(&s, made);
    assert_eq!(kept.edits.len(), 1, "one edit: {:?}", kept.edits);
    assert_eq!(kept.edits[0].mode, CpMode::Plane);
    // Ten steps of 0.1 are 1, as typed.
    assert_eq!(kept.edits[0].vector, [0.0, 3.0, 0.0]);
    assert_eq!(kept.edits[0].also.len(), 1);
    round_trip(&mut s, made);
}

#[test]
fn a_box_and_single_points_are_picked() {
    let mut s = Session::new();
    let flat = skin(&mut s, 0.0);
    assert!(s.run("ff_control_points"));
    s.click(flat, false);
    // Handles run row by row: 7 or 6 to a row, whichever way the net lies.
    s.click_handle(8);
    s.set_field("f_ff_cp_pick", choice(4));
    s.click_handle(16);
    s.set_field("f_ff_cp_mode", choice(1));
    s.set_field("f_ff_cp_y", FieldValue::Length(3.0));
    let first = s.overlay().points.len();
    assert!(first >= 4, "{first}");
    s.set_field("f_ff_cp_pick", choice(1));
    s.click_handle(30);
    assert_eq!(s.overlay().points.len(), first + 1);
    s.click_handle(30);
    assert_eq!(s.overlay().points.len(), first);
    let made = ok(&mut s);
    let edit = &points(&s, made).edits[0];
    let CpBox { from, to } = edit.also[0];
    assert!(from[0] < to[0] && from[1] <= to[1]);
    round_trip(&mut s, made);
}

#[test]
fn a_joint_that_breaks_is_told_and_held() {
    let mut s = Session::new();
    let left = skin(&mut s, 0.0);
    let right = skin(&mut s, 60.0);
    assert!(s.run("ff_control_points"));
    s.click(left, false);
    // The two lie in one plane: the joint asks for three rows.
    assert_eq!(
        s.field_text("f_ff_cp_joints"),
        "All joints are as they were."
    );
    let near = at(&s, p3(50.0, 0.0, 25.0));
    s.click_handle(near);
    s.drag_handle(near, DVec3::Y * 2.0);
    let told = s.field_text("f_ff_cp_joints");
    let name = &s.cx.doc.feature(right).unwrap().name.clone();
    assert!(
        told.contains(name.as_str()) && told.contains("hold 3 rows"),
        "{told}"
    );
    // A point the joint can spare starts with the rows held.
    let free = at(&s, p3(10.0, 0.0, 25.0));
    s.click_handle(free);
    s.press("f_ff_cp_hold");
    s.set_field("f_ff_cp_mode", choice(1));
    s.set_field("f_ff_cp_radius", whole_number(6));
    s.set_field("f_ff_cp_y", FieldValue::Length(4.0));
    let made = ok(&mut s);
    let kept = points(&s, made);
    assert_eq!(kept.edits.len(), 2);
    assert_eq!(
        kept.edits[1].held.iter().sum::<u32>(),
        3,
        "{:?}",
        kept.edits[1]
    );
}

#[test]
fn a_half_ends_on_its_plane() {
    let mut s = Session::new();
    let flat = skin(&mut s, 0.0);
    assert!(s.run("ff_control_points"));
    s.click(flat, false);
    into_box(&mut s, "f_ff_half");
    let plane = id_of(&s, "yz plane");
    s.click(plane, false);
    s.set_field("f_ff_half_smooth", FieldValue::Bool(true));
    let border = at(&s, p3(0.0, 0.0, 25.0));
    s.click_handle(border);
    s.drag_handle(border, p3(3.0, 5.0, 0.0));
    let made = ok(&mut s);
    let Surface::Bspline(half) = &sheet(&s, made).faces[0].surface else {
        panic!("a free-form face");
    };
    let [[u0, u1], [v0, v1]] = half.domain();
    let (u, v) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
    // The middle of the border on the plane, and the next one along it.
    let middles = [(u0, v), (u1, v), (u, v0), (u, v1)].map(|(u, v)| DVec2::new(u, v));
    let on = |uv: &&DVec2| half.eval(**uv).x.abs();
    let uv = *middles
        .iter()
        .min_by(|a, b| on(a).total_cmp(&on(b)))
        .unwrap();
    let p = half.eval(uv);
    // The border stays on the plane, and the skin leaves it square.
    assert!(p.x.abs() < 1e-9 && p.y > 1.0, "{p}");
    assert!(half.normal(uv).x.abs() < 1e-9);
    assert!(points(&s, made).half.unwrap().smooth);
    round_trip(&mut s, made);
}

#[test]
fn a_light_patch_between_four_points() {
    let mut s = Session::new();
    let corners = [
        p3(0.0, 0.0, 0.0),
        p3(100.0, 0.0, 10.0),
        p3(100.0, 80.0, 0.0),
        p3(0.0, 80.0, 20.0),
    ]
    .map(|p| point_at(&mut s, p));
    s.click_empty();
    assert!(s.run("gsd_fill"));
    s.set_field("f_gsd_fill_light", FieldValue::Bool(true));
    into_box(&mut s, "f_gsd_fill_boundary");
    for c in corners {
        s.click(c, false);
    }
    s.set_field("f_gsd_fill_count_u", whole_number(5));
    let patch = ok(&mut s);
    let Surface::Bspline(b) = &sheet(&s, patch).faces[0].surface else {
        panic!("a free-form face");
    };
    assert_eq!((b.count(), b.degree()), ([5, 6], [3, 3]));
    assert!(b.eval(DVec2::splat(0.5)).distance(p3(50.0, 40.0, 7.5)) < 1e-9);
    // It goes straight to its control points.
    assert!(s.run("ff_control_points"));
    s.click(patch, false);
    assert_eq!(s.overlay().handles.len(), 30);
    s.cancel();
    round_trip(&mut s, patch);
}
