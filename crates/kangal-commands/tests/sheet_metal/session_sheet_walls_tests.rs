// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls of every day (docs/design/sheetmetal-walls.md): a section drawn as an
//! open line, tabs and further plates, walls told by their neighbours, hems by
//! their gap, joggles and closed corners.

use super::sheet_corner_tests::{bounds, click_edge};
use super::sheet_options_tests::{plate, sketch, volume};
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::sheet::KFactor;
use std::f64::consts::PI;

/// The sheet of `plate`.
const T: f64 = 2.0;
const R: f64 = 3.0;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5, "{a} is not {b}");
}

fn made(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    s.cx.committed.expect("a feature was made")
}

/// How long and how wide the flat pattern is.
fn flat(s: &Session) -> DVec2 {
    let body = s.cx.build.shapes[0].feature;
    s.flat_pattern(body).expect("a flat pattern").extent()
}

fn lines(points: &[(f64, f64)], closed: bool) -> Vec<SketchEntity> {
    let p: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.0, p.1)).collect();
    let count = p.len() - usize::from(!closed);
    let line = |i: usize| SketchEntity::Line {
        a: p[i],
        b: p[(i + 1) % p.len()],
    };
    (0..count).map(line).collect()
}

fn allowance(turn: f64) -> f64 {
    turn * (R + KFactor::din(R, T) * T)
}

#[test]
fn a_channel_is_drawn_as_its_section() {
    let mut s = Session::new();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(R));
    s.ok();
    let hat = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 30.0),
        (60.0, 30.0),
        (60.0, 0.0),
        (80.0, 0.0),
    ];
    let section = sketch(&mut s, lines(&hat, false));
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(section, false);
    s.set_field("f_sm_wall_length", FieldValue::Length(120.0));
    s.set_field("f_sm_wall_back", FieldValue::Length(30.0));
    let wall = made(&mut s);
    // Every corner takes R + T or R from both its legs: 4 (2 R + T) in all.
    let long = 140.0 - 4.0 * (2.0 * R + T) + 4.0 * allowance(PI / 2.0);
    close(flat(&s).max_element(), 150.0_f64.max(long));
    close(flat(&s).min_element(), 150.0_f64.min(long));
    let (lo, hi) = bounds(&s);
    close(lo.z, -30.0);
    close(hi.z, 120.0);
    let before = volume(&s);
    // The length is a parameter, and the file opens with the same part.
    s.activate(wall);
    s.set_field("f_sm_wall_length", FieldValue::Length(60.0));
    s.set_field(
        "f_sm_wall_stays",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 5,
        },
    );
    made(&mut s);
    close(volume(&s), before * 90.0 / 150.0);
    let again = parts::reopen(&s);
    close(volume(&again), volume(&s));
}

#[test]
fn a_box_is_closed_at_all_corners_at_once() {
    let mut s = Session::new();
    plate(&mut s, 120.0, 80.0, 0);
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    let p = [(0.0, 0.0), (120.0, 0.0), (120.0, 80.0), (0.0, 80.0)];
    let p = p.map(|p| DVec3::new(p.0, p.1, T));
    for i in 0..4 {
        click_edge(&mut s, p[i], p[(i + 1) % 4]);
    }
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(30.0));
    made(&mut s);
    let open = volume(&s);
    s.click_empty();
    assert!(s.run("sm_close"));
    s.set_field("f_sm_close_gap", FieldValue::Length(0.5));
    let corners = made(&mut s);
    // Of two walls the earlier keeps its length and runs to the outer corner,
    // the later ends R + T before it. Now the inner edges of both lie T and half
    // a gap across the corner from it, g / sqrt 2 along the wall: the one is cut
    // back by T + g / sqrt 2, the other goes on by R - g / sqrt 2.
    let further = (R - T) - 0.5 * 2.0_f64.sqrt();
    let straight = 30.0 - (R + T);
    close(volume(&s) - open, 4.0 * further * straight * T);
    // One wall over the other, and one corner left open.
    s.activate(corners);
    parts::choose(&mut s, "f_sm_close_form", "sm_close_over");
    // The one over reaches the outer corner, the other ends T + g before it.
    let covered = R - 0.5;
    let made_id = made(&mut s);
    assert_eq!(made_id, corners);
    close(volume(&s) - open, 4.0 * covered * straight * T);
    assert!(matches!(
        s.cx.doc.feature(corners).map(|f| &f.kind),
        Some(FeatureKind::SmClose(_))
    ));
    flat(&s);
}

#[test]
fn a_hem_is_told_by_its_gap() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 60.0, 0);
    s.click_empty();
    assert!(s.run("sm_hem"));
    let edge = [DVec3::new(100.0, 0.0, T), DVec3::new(100.0, 60.0, T)];
    click_edge(&mut s, edge[0], edge[1]);
    s.set_field("f_sm_flange_length", FieldValue::Length(12.0));
    parts::choose(&mut s, "f_sm_hem_form", "sm_hem_open");
    s.set_field("f_sm_hem_gap", FieldValue::Length(8.0));
    let hem = made(&mut s);
    close(bounds(&s).1.z, 2.0 * T + 8.0);
    let arc = PI * (4.0 + KFactor::din(4.0, T) * T);
    close(flat(&s).x, 100.0 + arc + 12.0);
    // Pressed shut: its flat length is measured, not worked out.
    s.activate(hem);
    parts::choose(&mut s, "f_sm_hem_form", "sm_hem_closed");
    s.set_field("f_sm_hem_measured", FieldValue::Bool(true));
    s.set_field("f_sm_hem_flat", FieldValue::Length(0.86));
    made(&mut s);
    close(flat(&s).x, 100.0 + 0.86 + 12.0);
    // Rolled round a wire; too long an end runs into the sheet.
    s.activate(hem);
    parts::choose(&mut s, "f_sm_hem_form", "sm_hem_rolled");
    s.set_field("f_sm_flange_length", FieldValue::Length(4.0));
    s.ok();
    assert!(s.error.is_some());
    s.set_field("f_sm_flange_length", FieldValue::Length(1.0));
    made(&mut s);
}

#[test]
fn a_wall_goes_up_to_a_plane_and_leans() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 60.0, 0);
    s.click_empty();
    assert!(s.run("ref_plane"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(45.0));
    let lid = made(&mut s);
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    let edge = [DVec3::new(100.0, 0.0, T), DVec3::new(100.0, 60.0, T)];
    click_edge(&mut s, edge[0], edge[1]);
    s.set_field("f_sm_up_to", FieldValue::Bool(true));
    s.click(lid, false);
    s.set_field("f_sm_up_to_offset", FieldValue::Length(1.5));
    parts::choose(&mut s, "f_sm_wall_on_edge_place", "sm_place_bend");
    let wall = made(&mut s);
    let (_, hi) = bounds(&s);
    close(hi.z, 43.5);
    // The bend starts at the edge.
    close(hi.x, 100.0 + R + T);
    let square = volume(&s);
    s.activate(wall);
    s.set_field("f_sm_ends", FieldValue::Bool(true));
    let lean = -20.0_f64.to_radians();
    s.set_field("f_sm_end_start", FieldValue::Angle(lean));
    s.set_field("f_sm_end_end", FieldValue::Angle(0.0));
    made(&mut s);
    let high = 43.5 - (R + T);
    close(
        square - volume(&s),
        high * high * lean.tan().abs() / 2.0 * T,
    );
}

#[test]
fn a_tab_and_a_joggle_keep_one_sheet() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 60.0, 0);
    let whole = volume(&s);
    let lug = [(20.0, -15.0), (40.0, -15.0), (40.0, 5.0), (20.0, 5.0)];
    let area = sketch(&mut s, lines(&lug, true));
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(area, false);
    made(&mut s);
    close(volume(&s) - whole, 20.0 * 15.0 * T);
    let line = sketch(&mut s, lines(&[(70.0, 0.0), (70.0, 60.0)], false));
    s.click_empty();
    assert!(s.run("sm_joggle"));
    s.click(line, false);
    s.set_field("f_sm_joggle_height", FieldValue::Length(T + 0.1));
    made(&mut s);
    close(flat(&s).x, 100.0);
    close(bounds(&s).1.z, 2.0 * T + 0.1);
}
