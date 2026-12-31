// SPDX-License-Identifier: AGPL-3.0-or-later
//! Match Surface on all sides at once, both surfaces half the way, and rows put
//! into an edited net (docs/design/match-and-fill.md).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::steps::*;
use glam::{DVec2, DVec3};

/// A flat skin over x from 0 to 60 and z from 0 to 50 at `y`, 7 by 6 points.
fn skin(s: &mut Session, y: f64) -> FeatureId {
    let flat = wall(s, "xy plane", &run_of_lines(&[v(0.0, y), v(60.0, y)]), 50.0);
    assert!(s.run("ff_rebuild"));
    s.click(flat, false);
    s.set_field("f_ff_count_u", whole_number(7));
    s.set_field("f_ff_count_v", whole_number(6));
    ok(s)
}

#[test]
fn a_patch_meets_four_walls_at_once() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(-50.0, 0.0), v(110.0, 0.0)]);
    let floor = wall(&mut s, "xy plane", &line, 80.0);
    let patch = skin(&mut s, 3.0);
    assert!(s.run("ff_match_surface"));
    s.set_field("f_ff_keep_opposite", FieldValue::Bool(false));
    let edges = [
        p3(0.0, 3.0, 25.0),
        p3(60.0, 3.0, 25.0),
        p3(30.0, 3.0, 0.0),
        p3(30.0, 3.0, 50.0),
    ];
    for at in edges {
        click_edge(&mut s, patch, at);
        // The face itself: met where the edge falls on it.
        click_face(&mut s, floor, p3(-20.0, 0.0, 10.0));
    }
    s.set_field("f_ff_order4", choice(2));
    let made = ok(&mut s);
    let face = &sheet(&s, made).faces[0].surface;
    let d = face.domain();
    for k in 0..=20 {
        let t = f64::from(k) / 20.0;
        for (x, y) in [(0.0, t), (1.0, t), (t, 0.0), (t, 1.0)] {
            let uv = DVec2::new(
                d.u[0] + (d.u[1] - d.u[0]) * x,
                d.v[0] + (d.v[1] - d.v[0]) * y,
            );
            let p = face.eval(uv);
            assert!(p.y.abs() < 1e-4, "{p}");
            assert!(face.normal(uv).cross(DVec3::Y).length() < 1e-3);
        }
    }
    let reading = s.cx.build.reading(made).expect("a reading");
    assert_eq!(reading.within(), Some(true), "{reading:?}");
    round_trip(&mut s, made);
}

#[test]
fn both_surfaces_go_half_the_way() {
    let mut s = Session::new();
    let line = |a: [f64; 2], b: [f64; 2]| run_of_lines(&[v(a[0], a[1]), v(b[0], b[1])]);
    let left = wall(&mut s, "xy plane", &line([-30.0, 0.0], [0.0, 0.0]), 40.0);
    let right = wall(&mut s, "xy plane", &line([0.0, 0.2], [30.0, 0.2]), 40.0);
    assert!(s.run("ff_match_surface"));
    click_edge(&mut s, left, p3(0.0, 0.0, 20.0));
    click_edge(&mut s, right, p3(0.0, 0.2, 20.0));
    s.set_field("f_ff_both", FieldValue::Bool(true));
    let made = ok(&mut s);
    let skin = sheet(&s, made);
    assert_eq!(skin.faces.len(), 2);
    for face in &skin.faces {
        let p = face.surface.eval(face.surface.project(p3(0.0, 0.1, 20.0)));
        assert!(p.distance(p3(0.0, 0.1, 20.0)) < 1e-3, "{p}");
    }
    // The result holds both: the two it is made of are hidden.
    for id in [left, right] {
        assert!(s.cx.doc.feature(id).unwrap().hidden);
    }
    round_trip(&mut s, made);
}

#[test]
fn a_row_is_added_and_the_edits_stay() {
    let mut s = Session::new();
    let flat = skin(&mut s, 0.0);
    assert!(s.run("ff_control_points"));
    s.click(flat, false);
    s.click_handle(3 * 6 + 2);
    s.set_field("f_ff_cp_distance", FieldValue::Length(5.0));
    let bump = |s: &Session, id: FeatureId| {
        let face = &sheet(s, id).faces[0].surface;
        let d = face.domain();
        let at = |a: [f64; 2]| 0.5 * (a[0] + a[1]);
        face.eval(DVec2::new(at(d.u), at(d.v)))
    };
    assert_eq!(s.overlay().handles.len(), 42);
    s.press("f_ff_cp_apply");
    let made = s.cx.doc.state.features.last().unwrap().id;
    let before = bump(&s, made);
    assert!(before.y.abs() > 0.5, "{before}");
    s.press("f_ff_cp_add_u");
    assert_eq!(s.overlay().handles.len(), 48);
    s.press("f_ff_cp_raise_v");
    let finer = s.overlay().handles.len();
    assert!(finer > 48, "{finer}");
    s.ok();
    assert_eq!(s.error, None);
    assert!(bump(&s, made).distance(before) < 1e-9);
    // Taken back twice, the first edit is there to change again.
    s.activate(made);
    s.press("f_ff_cp_add_back");
    s.press("f_ff_cp_add_back");
    assert_eq!(s.overlay().handles.len(), 42);
    s.set_field("f_ff_cp_distance", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(bump(&s, made).y.abs() < 1e-9);
}
