// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamps and marks (docs/design/sheetmetal-stamps.md) through the dialogs:
//! their volumes worked out by hand, their copies, the flat pattern and the
//! file for the cutter, and the punches of the shop.

use super::sheet_options_tests::{plate, sketch, volume};
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts;
use crate::session::Session;
use crate::sheet_metal::{flat_drawing, FlatDrawing};
use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_kernel::draw2d::{LineType, Prim};
use kangal_kernel::sheet::FlatPattern;
use std::f64::consts::PI;

const T: f64 = 2.0;
/// Of the plate 200 x 100 x 2.
const WHOLE: f64 = 40_000.0;
/// What a dimple 40 across, 5 high, at 60 degrees with both radii 2 adds.
const DIMPLE: f64 = 2987.229981 - 800.0 * PI;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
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

fn points(s: &mut Session, at: &[(f64, f64)]) -> FeatureId {
    let point = |p: &(f64, f64)| SketchEntity::Point {
        p: DVec2::new(p.0, p.1),
    };
    sketch(s, at.iter().map(point).collect())
}

/// Stamp with a sketch picked.
fn open(s: &mut Session, places: FeatureId, form: &str) {
    s.click_empty();
    assert!(s.run("sm_stamp"));
    s.click(places, false);
    parts::choose(s, "f_sm_stamp_form", form);
}

fn sizes(s: &mut Session) {
    s.set_field("f_sm_stamp_depth", FieldValue::Length(5.0));
    s.set_field("f_sm_stamp_angle", FieldValue::Angle(60_f64.to_radians()));
}

pub(super) fn dimples(s: &mut Session, at: &[(f64, f64)]) -> FeatureId {
    let places = points(s, at);
    open(s, places, "sm_stamp_dimple");
    s.set_field("f_sm_stamp_diameter", FieldValue::Length(40.0));
    sizes(s);
    made(s)
}

#[test]
fn dimples_stand_at_every_point_and_leave_the_flat_as_it_is() {
    let mut s = Session::new();
    // Nothing picked: the dialog waits and OK says what is missing.
    plate(&mut s, 200.0, 100.0, 0);
    s.click_empty();
    assert!(s.run("sm_stamp"));
    s.ok();
    assert_eq!(s.error, Some("err_sm_stamp_no_sketch"));
    s.cancel();
    let stamp = dimples(&mut s, &[(50.0, 50.0), (150.0, 50.0)]);
    close(volume(&s), WHOLE + 2.0 * DIMPLE);
    let pattern = flat(&s);
    close(pattern.region.outer.exact_area().abs(), 20_000.0);
    assert!(pattern.region.holes.is_empty());

    // Every face has a name of its own.
    let shape = &s.cx.build.shapes[0];
    let mut names = shape.faces.to_vec();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), shape.solid.faces.len());
    let of_stamp = shape.faces.iter().filter(|f| f.feature == stamp);
    assert_eq!(of_stamp.count(), 2 * (3 * 6 + 2));

    // The file for the cutter: signs on their own layer, none of them cut.
    let signs = |turned| {
        let show = FlatDrawing {
            turned,
            ..FlatDrawing::default()
        };
        let sheet = flat_drawing(&pattern, show);
        let of = |line| sheet.strokes.iter().filter(move |p| p.pen.line == line);
        assert_eq!(of(LineType::Continuous).count(), 4);
        let words = of(LineType::Mark).filter_map(|p| match &p.prim {
            Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        });
        words.collect::<Vec<_>>()
    };
    assert_eq!(signs(false), ["UP 5", "UP 5"]);
    assert_eq!(signs(true), ["DOWN 5", "DOWN 5"]);

    // Saved, opened, and changed.
    let mut t = parts::reopen(&s);
    assert_eq!(t.cx.build.errors, vec![]);
    close(volume(&t), WHOLE + 2.0 * DIMPLE);
    t.activate(stamp);
    t.set_field("f_sm_stamp_reverse", FieldValue::Bool(true));
    made(&mut t);
    close(volume(&t), WHOLE + 2.0 * DIMPLE);
}

#[test]
fn a_stamp_is_copied_by_a_pattern() {
    let mut s = Session::new();
    plate(&mut s, 200.0, 100.0, 0);
    dimples(&mut s, &[(30.0, 50.0)]);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    let yz = s.cx.doc.state.features.iter();
    let yz = yz.into_iter().find(|f| f.name == "yz plane").unwrap().id;
    s.click(yz, false);
    let count = FieldValue::Integer {
        value: 3,
        min: 1,
        max: 100,
    };
    s.set_field("f_pat_instances1", count);
    s.set_field("f_pat_spacing1", FieldValue::Length(60.0));
    made(&mut s);
    close(volume(&s), WHOLE + 3.0 * DIMPLE);
}

#[test]
fn a_bead_follows_its_line() {
    let mut s = Session::new();
    plate(&mut s, 200.0, 100.0, 0);
    let line = |to: f64| SketchEntity::Line {
        a: DVec2::new(40.0, 50.0),
        b: DVec2::new(to, 50.0),
    };
    let width = 10.0 + 2.0 * 6.350853;
    let mut volumes = Vec::new();
    for to in [80.0, 140.0] {
        let path = sketch(&mut s, vec![line(to)]);
        open(&mut s, path, "sm_stamp_bead");
        s.set_field("f_sm_stamp_width", FieldValue::Length(width));
        sizes(&mut s);
        made(&mut s);
        volumes.push(volume(&s));
        assert!(s.run("undo"));
    }
    let more = volumes[1] - volumes[0];
    assert!(
        (more - (3262.220732 - 60.0 * width * T)).abs() < 1e-3,
        "{more}"
    );
    // A dimple does not follow a line.
    let path = sketch(&mut s, vec![line(80.0)]);
    open(&mut s, path, "sm_stamp_dimple");
    s.ok();
    assert_eq!(s.error, Some("err_sm_stamp_points"));
}

#[test]
fn every_form_opens_with_sizes_that_can_be_made() {
    let mut s = Session::new();
    plate(&mut s, 200.0, 100.0, 0);
    let place = points(&mut s, &[(100.0, 50.0)]);
    for form in [
        "sm_stamp_dimple",
        "sm_stamp_field",
        "sm_stamp_bead",
        "sm_stamp_louvre",
        "sm_stamp_bridge",
        "sm_stamp_tab",
        "sm_stamp_collar",
        "sm_stamp_part_way",
    ] {
        open(&mut s, place, form);
        s.ok();
        assert_eq!(s.error, None, "{form}");
        assert_eq!(s.cx.build.errors, vec![], "{form}");
        let pattern = flat(&s);
        close(pattern.region.outer.exact_area().abs(), 20_000.0);
        let holes = usize::from(form == "sm_stamp_collar");
        assert_eq!(pattern.region.holes.len(), holes, "{form}");
        assert!(s.run("undo"));
    }
}

#[test]
fn a_punch_of_the_shop_gives_its_sizes() {
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("make_shop"));
    parts::choose(&mut s, "f_make_which", "mkt_punches");
    s.press("f_make_rows_read");
    s.cx.file_request.take();
    let text = "name,form,diameter,height,angle,foot,top\nP 40,dimple,40,5,60,2,2\n";
    s.text_file("f_make_table_file", "punches.csv", text);
    assert_eq!(s.sheet("f_make_rows").rows.len(), 1);
    s.ok();
    assert_eq!(s.error, None);

    plate(&mut s, 200.0, 100.0, 0);
    let place = points(&mut s, &[(100.0, 50.0)]);
    open(&mut s, place, "sm_stamp_dimple");
    parts::choose(&mut s, "f_sm_stamp_punch", "P 40");
    let stamp = made(&mut s);
    close(volume(&s), WHOLE + DIMPLE);
    let punch = |s: &Session| match &s.cx.doc.feature(stamp).unwrap().kind {
        FeatureKind::SmStamp(x) => x.punch.clone(),
        other => panic!("{}", other.tag()),
    };
    assert_eq!(punch(&s).as_deref(), Some("P 40"));
    // A size changed by hand is no longer the punch's.
    s.activate(stamp);
    s.set_field("f_sm_stamp_depth", FieldValue::Length(4.0));
    made(&mut s);
    assert_eq!(punch(&s), None);
}

#[test]
fn marks_are_engraved_and_never_cut() {
    let mut s = Session::new();
    plate(&mut s, 200.0, 100.0, 0);
    let line = SketchEntity::Line {
        a: DVec2::new(50.0, 50.0),
        b: DVec2::new(150.0, 50.0),
    };
    let point = SketchEntity::Point {
        p: DVec2::new(100.0, 70.0),
    };
    let drawn = sketch(&mut s, vec![line, point]);
    s.click_empty();
    assert!(s.run("sm_mark"));
    s.click(drawn, false);
    s.set_field_text("f_sm_mark_text", "A 12");
    let mark = made(&mut s);
    // Only drawn to begin with.
    close(volume(&s), WHOLE);
    s.activate(mark);
    s.set_field("f_sm_mark_depth", FieldValue::Length(0.5));
    s.set_field("f_sm_mark_width", FieldValue::Length(1.0));
    made(&mut s);
    // A groove with round ends.
    close(volume(&s), WHOLE - 0.5 * (100.0 + PI / 4.0));
    let sheet = flat_drawing(&flat(&s), FlatDrawing::default());
    let marks = sheet
        .strokes
        .iter()
        .filter(|p| p.pen.line == LineType::Mark);
    let marks: Vec<_> = marks.map(|p| &p.prim).collect();
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(marks
        .iter()
        .any(|p| matches!(p, Prim::Text { text, .. } if text == "A 12")));
    let t = parts::reopen(&s);
    close(volume(&t), WHOLE - 0.5 * (100.0 + PI / 4.0));
}
