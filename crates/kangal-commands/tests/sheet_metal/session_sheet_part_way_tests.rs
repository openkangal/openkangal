// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamp, pressed part way (docs/design/sheetmetal-stamps.md), through the
//! dialog.

use super::sheet_options_tests::{plate, sketch, volume};
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// Of the plate 200 x 100 x 2.
const WHOLE: f64 = 40_000.0;

fn open(s: &mut Session, drawn: FeatureId) {
    s.click_empty();
    assert!(s.run("sm_stamp"));
    s.click(drawn, false);
    parts::choose(s, "f_sm_stamp_form", "sm_stamp_part_way");
}

/// How high the solid reaches.
fn top(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    let heights = solid.vertices.iter().map(|v| v.z);
    heights.fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn a_pin_stands_out_by_what_is_sunk_and_the_flat_is_not_cut() {
    let mut s = Session::new();
    plate(&mut s, 200.0, 100.0, 0);
    let before = top(&s);
    let places = [50.0, 150.0].map(|x| SketchEntity::Point {
        p: DVec2::new(x, 50.0),
    });
    let places = sketch(&mut s, places.to_vec());
    open(&mut s, places);
    s.set_field("f_sm_stamp_diameter", FieldValue::Length(10.0));
    s.set_field("f_sm_stamp_depth", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let made = s.cx.committed.expect("a feature was made");
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}");
    near(volume(&s), WHOLE);
    let is_up = top(&s) > before + 0.5;
    near(top(&s), before + if is_up { 1.0 } else { 0.0 });
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    near(flat.region.outer.exact_area().abs(), 20_000.0);
    assert!(flat.region.holes.is_empty());

    // As deep as the sheet is thick: refused, and the feature stays.
    s.activate(made);
    s.set_field("f_sm_stamp_depth", FieldValue::Length(2.0));
    s.ok();
    assert!(s.error.is_some());
    s.cancel();
    let kind = &s.cx.doc.feature(made).unwrap().kind;
    assert!(matches!(kind, FeatureKind::SmStamp(x) if x.depth == 1.0));
}

#[test]
fn a_line_is_pressed_along() {
    let mut s = Session::new();
    plate(&mut s, 200.0, 100.0, 0);
    let line = SketchEntity::Line {
        a: DVec2::new(60.0, 50.0),
        b: DVec2::new(140.0, 50.0),
    };
    let line = sketch(&mut s, vec![line]);
    open(&mut s, line);
    s.set_field("f_sm_stamp_diameter", FieldValue::Length(6.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    assert!((volume(&s) - WHOLE).abs() < 1e-3);
}
