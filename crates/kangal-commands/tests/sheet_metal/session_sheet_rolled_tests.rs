// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolled walls, transitions and sheets from solids (docs/design/
//! sheetmetal-rolled.md, sheetmetal-from-solid.md) through the dialogs, against
//! flat sizes worked out by hand. The sheet is 2 mm thick, the radius 4 mm.

use super::sheet_options_tests::{sketch, volume};
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts::{self, v2, v3};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_kernel::sheet::FlatPattern;
use std::f64::consts::PI;

const T: f64 = 2.0;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

/// A part with sheet metal parameters and nothing else.
fn part() -> Session {
    let mut s = Session::new();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}

fn made(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    s.cx.committed.expect("a feature was made")
}

fn flat(s: &Session) -> FlatPattern {
    let body = s.cx.build.shapes[0].feature;
    s.flat_pattern(body).expect("a flat pattern")
}

fn circle(s: &mut Session, radius: f64) -> FeatureId {
    let center = DVec2::ZERO;
    sketch(s, vec![SketchEntity::Circle { center, radius }])
}

#[test]
fn a_tube_is_rolled_from_a_circle() {
    let mut s = part();
    let round = circle(&mut s, 50.0);
    s.click_empty();
    assert!(s.run("sm_rolled"));
    // An empty box is never an error; OK says what is missing.
    s.ok();
    assert_eq!(s.error, Some("err_sm_rolled_no_sketch"));
    s.click(round, false);
    s.set_field("f_sm_rolled_length", FieldValue::Length(60.0));
    let id = made(&mut s);
    let e = flat(&s).extent();
    close(e.x.max(e.y), 307.876080);
    close(volume(&s), 307.876080 * 60.0 * T);
    // With a slit; the outer diameter becomes the inner one.
    s.activate(id);
    s.set_field("f_sm_rolled_slit", FieldValue::Length(1.0));
    parts::choose(&mut s, "f_sm_rolled_size", "sm_rolled_inner");
    made(&mut s);
    let e = flat(&s).extent();
    close(e.x.max(e.y), 2.0 * PI * 51.0 - 1.0);
    let again = parts::reopen(&s);
    close(volume(&again), volume(&s));
}

#[test]
fn a_cone_is_the_last_step_of_its_sheet() {
    let mut s = part();
    let round = circle(&mut s, 50.0);
    s.click_empty();
    assert!(s.run("sm_rolled"));
    s.click(round, false);
    parts::choose(&mut s, "f_sm_rolled_form", "sm_rolled_cone");
    s.set_field("f_sm_rolled_other", FieldValue::Length(60.0));
    s.set_field("f_sm_rolled_length", FieldValue::Length(60.0));
    // Straight ends and a second length belong to a tube.
    assert!(!parts::has_row(&s, "f_sm_rolled_back"));
    made(&mut s);
    // Told by the outer face: middle radii 29.051317 and 49.051317.
    let slant = (20_f64.powi(2) + 60_f64.powi(2)).sqrt();
    let area = PI * (29.051317 + 49.051317) * slant;
    close(volume(&s), area * T);
    close(flat(&s).region.outer.exact_area(), area);
    // Nothing of sheet metal follows it.
    let hole = circle(&mut s, 5.0);
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(hole, false);
    s.ok();
    assert!(s.error.is_some());
    s.cancel();
}

/// A square of 100 to a round of 60, 80 above it, folded.
pub(super) fn square_to_round(s: &mut Session) -> FeatureId {
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let p = [(-50.0, -50.0), (50.0, -50.0), (50.0, 50.0), (-50.0, 50.0)];
    let p = p.map(|p| DVec2::new(p.0, p.1));
    let lines = (0..4).map(|i| SketchEntity::Line {
        a: p[i],
        b: p[(i + 1) % 4],
    });
    let low = sketch(s, lines.collect());
    s.click_empty();
    assert!(s.run("ref_plane"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(80.0));
    let plane = made(s);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane, false);
    parts::circle(s, v2(0.0, 0.0), 30.0);
    let high = parts::exit(s);
    s.click_empty();
    assert!(s.run("sm_transition"));
    s.click(low, false);
    s.click(high, false);
    made(s)
}

#[test]
fn square_to_round_folds_flat() {
    let mut s = Session::new();
    let id = square_to_round(&mut s);
    let folded = flat(&s);
    let formed = folded.part.formed.as_ref().expect("a formed sheet");
    assert_eq!(formed.lines.len(), 20);
    // Without folds: the area of the note, and nothing to bend along a line.
    s.activate(id);
    parts::choose(&mut s, "f_sm_transition_form", "sm_transition_smooth");
    made(&mut s);
    let smooth = flat(&s);
    let area = smooth.region.outer.exact_area();
    assert!((24668.970870..24690.662975).contains(&area), "{area}");
    let formed = smooth.part.formed.as_ref().expect("a formed sheet");
    assert!(formed.lines.is_empty());
}

/// A block 60 x 60 x 30 with a room in it, open above, walls 2 mm.
fn shelled(s: &mut Session) {
    let low = parts::sketch_on(s, "xy plane");
    parts::rectangle(s, v2(0.0, 0.0), v2(60.0, 60.0));
    parts::exit(s);
    parts::pad(s, low, 30.0);
    let top = parts::sketch_on_face(s, v3(30.0, 30.0, 30.0));
    let corners = [v3(2.0, 2.0, 30.0), v3(58.0, 58.0, 30.0)].map(|p| parts::at(s, p));
    parts::rectangle(s, corners[0], corners[1]);
    parts::exit(s);
    parts::pocket(s, top, 28.0);
}

#[test]
fn a_shelled_block_becomes_a_sheet() {
    let mut s = part();
    shelled(&mut s);
    // The outer faces of the floor and of a wall, and the floor inside.
    let places = [
        v3(30.0, 30.0, 0.0),
        v3(30.0, 0.0, 15.0),
        v3(30.0, 30.0, 2.0),
    ];
    let names = |s: &Session| {
        places.map(|p| {
            let (_, sub) = parts::face_at(s, p);
            s.cx.build.shapes[0].name_of(sub)
        })
    };
    let before = names(&s);
    s.click_empty();
    assert!(s.run("sm_from_solid"));
    assert_eq!(parts::row(&s, "f_sm_solid_bent"), FieldValue::Count(4));
    assert_eq!(parts::row(&s, "f_sm_solid_opened"), FieldValue::Count(4));
    let id = made(&mut s);
    let e = flat(&s).extent();
    close(e.x, 111.082881);
    close(e.y, 111.082881);
    // It is a sheet like any other: a wall on the free edge of one of them.
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    parts::click_edge(&mut s, v3(30.0, 0.0, 30.0), false);
    made(&mut s);
    assert_eq!(flat(&s).part.bends.len(), 5);
    // Later features find the faces of the solid by the names they had.
    assert_eq!(names(&s), before);
    let again = parts::reopen(&s);
    close(volume(&again), volume(&s));
    // An edge picked to be opened is kept in the feature.
    s.activate(id);
    s.set_field("f_sm_solid_gap", FieldValue::Length(0.5));
    made(&mut s);
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::SmFromSolid(x) => assert_eq!(x.gap, Some(0.5)),
        other => panic!("{}", other.tag()),
    }
}

#[test]
fn a_solid_of_another_thickness_is_told() {
    let mut s = part();
    let low = parts::sketch_on(&mut s, "xy plane");
    parts::rectangle(&mut s, v2(0.0, 0.0), v2(60.0, 40.0));
    parts::exit(&mut s);
    parts::pad(&mut s, low, 3.0);
    s.click_empty();
    assert!(s.run("sm_from_solid"));
    s.ok();
    assert_eq!(s.error, Some("err_sm_solid_thickness"));
    let note = parts::note(&s, "f_sm_solid_state").expect("a note");
    assert!(note.contains("3.0000"), "{note}");
}
