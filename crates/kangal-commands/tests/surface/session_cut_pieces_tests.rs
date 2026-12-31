// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surfaces and curves cut and trimmed as one draws them
//! (docs/design/cutting-tools.md): along a curve on the surface, by the
//! pieces clicked, run on past a border; and the faces an offset folds at.

use crate::command::{FieldValue, Pick};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::{PI, TAU};

/// A quarter of a tube of radius 20 about z, 60 long.
fn quarter(s: &mut Session) -> FeatureId {
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(20.0, 0.0),
        end: v(0.0, 20.0),
    };
    wall(s, "xy plane", &[arc], 60.0)
}

fn on_tube(turn: f64, z: f64) -> DVec3 {
    p3(20.0 * turn.cos(), 20.0 * turn.sin(), z)
}

fn line(s: &mut Session, a: DVec3, b: DVec3) -> FeatureId {
    let ends = [a, b].map(|p| point_at(s, p));
    s.click(ends[0], false);
    s.click(ends[1], true);
    assert!(s.run("ref_line"));
    ok(s)
}

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

#[test]
fn a_tube_is_cut_along_a_curve_and_the_piece_is_clicked() {
    let mut s = Session::new();
    let tube = quarter(&mut s);
    let whole = area(&s, tube);
    near(whole, 20.0 * 0.5 * PI * 60.0);
    // A line on the tube at 30 degrees that stops inside at both ends.
    let trim = line(&mut s, on_tube(PI / 6.0, 10.0), on_tube(PI / 6.0, 35.0));
    assert!(s.run("gsd_split"));
    s.click(tube, false);
    s.click(trim, false);
    // As it is it parts nothing.
    s.set_field("f_gsd_split_extend", FieldValue::Bool(false));
    refused(&mut s, "err_cut_curve_ends");
    s.set_field("f_gsd_split_extend", FieldValue::Bool(true));
    // The piece under the click is kept: the narrow one.
    into_box(&mut s, "f_gsd_split_pieces");
    assert_eq!(s.overlay().handles.len(), 2);
    s.click_sub_at(
        tube,
        crate::naming::SubRef::Face(0),
        on_tube(0.2, 50.0),
        false,
    );
    let narrow = ok(&mut s);
    assert!((area(&s, narrow) - whole / 3.0).abs() < 1e-3);
    let mut opened = round_trip(&mut s, narrow);
    // Both pieces kept give the whole back; the rings choose too.
    opened.activate(narrow);
    into_box(&mut opened, "f_gsd_split_pieces");
    let rings = opened.overlay().handles.clone();
    let wide = rings
        .iter()
        .position(|p| p.y.atan2(p.x) > PI / 6.0)
        .unwrap();
    opened.click_handle(wide);
    opened.ok();
    assert_eq!(opened.error, None);
    assert!((area(&opened, narrow) - whole).abs() < 1e-3);
    assert_eq!(sheet(&opened, narrow).shells.len(), 1);
}

#[test]
fn a_curve_beside_the_surface_does_not_cut_it() {
    let mut s = Session::new();
    let tube = quarter(&mut s);
    let chord = line(&mut s, on_tube(0.0, 30.0), on_tube(0.5 * PI, 30.0));
    assert!(s.run("gsd_split"));
    s.click(tube, false);
    s.click(chord, false);
    refused(&mut s, "err_cut_curve_off");
}

#[test]
fn a_star_of_five_lines_is_trimmed_to_its_outline() {
    let mut s = Session::new();
    let at = |k: usize| {
        let a = TAU * (0.25 + (k % 5) as f64 / 5.0);
        v(50.0 * a.cos(), 50.0 * a.sin())
    };
    let lines: Vec<FeatureId> = (0..5)
        .map(|k| {
            let ends = run_of_lines(&[at(k), at(k + 2)]);
            sketch_on(&mut s, "xy plane", &ends)
        })
        .collect();
    assert!(s.run("gsd_trim"));
    for l in &lines {
        s.click(*l, false);
    }
    into_box(&mut s, "f_gsd_trim_pieces");
    assert_eq!(s.overlay().handles.len(), 15);
    s.press("f_gsd_trim_outline");
    let kept = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_gsd_trim_pieces");
    assert!(matches!(
        kept.unwrap().value,
        FieldValue::Slot {
            filled: Some(Pick::Several(10)),
            ..
        }
    ));
    let star = ok(&mut s);
    assert_eq!(wire(&s, star).edges.len(), 10);
    assert!((wire_length(&s, star) - 363.271264).abs() < 1e-5);
    round_trip(&mut s, star);
}

/// The plane z = x + 30 cuts a quarter tube along a quarter of an ellipse of
/// 20 by 20 sqrt 2; with the tube taken as endless, along all of it.
#[test]
fn a_cut_through_a_quarter_tube_runs_on_round_the_whole_ellipse() {
    let mut s = Session::new();
    let tube = quarter(&mut s);
    let slope = wall(
        &mut s,
        "zx plane",
        &run_of_lines(&[v(0.0, -30.0), v(60.0, 30.0)]),
        50.0,
    );
    for f in [tube, slope] {
        assert_eq!(s.cx.build.error(f), None);
    }
    assert!(s.run("gsd_intersection"));
    s.click(tube, false);
    s.click(slope, false);
    s.set_field("f_isect_extend1", FieldValue::Bool(true));
    s.set_field("f_isect_extend2", FieldValue::Bool(true));
    let round = ok(&mut s);
    let long = wire_length(&s, round);
    assert!((long - 152.807912).abs() < 1e-4, "{long}");
}

/// A gutter: flat, half a tube of radius 5, flat. 8 towards the middle of the
/// bend does not go; without the bend the flat parts do.
#[test]
fn faces_an_offset_cannot_follow_are_left_out_by_one_press() {
    let mut s = Session::new();
    let bend = SketchEntity::Arc {
        center: v(40.0, 5.0),
        start: v(40.0, 0.0),
        end: v(45.0, 5.0),
    };
    let mut profile = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    profile.push(bend);
    profile.extend(run_of_lines(&[v(45.0, 5.0), v(45.0, 45.0)]));
    let gutter = wall(&mut s, "xy plane", &profile, 30.0);
    assert!(s.run("gsd_offset"));
    s.click(gutter, false);
    s.set_field("f_offset_distance", FieldValue::Length(8.0));
    // One of the two sides is the hollow one.
    if s.dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "f_offset_leave_out")
    {
        s.set_field("f_offset_reverse", FieldValue::Bool(true));
    }
    let button = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_offset_leave_out");
    assert!(button.is_some());
    refused(&mut s, "err_offset_curvature");
    s.press("f_offset_leave_out");
    let removed = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_offset_removed");
    let value = removed.unwrap().value;
    let filled = !matches!(value, FieldValue::Slot { filled: None, .. });
    assert!(filled, "{value:?}");
}
