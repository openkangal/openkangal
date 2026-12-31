// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room a shaken part needs (docs/design/response-cases.md, "Room it
//! needs").

use crate::analysis::ResponseValues;
use crate::bars::{analysis_of, clamp, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;

/// A bar held at one end and shaken up and down bends to both sides by the
/// same: its box grows above and below by what its end goes, sideways hardly.
#[test]
fn a_shaken_bar_needs_its_swing_above_and_below() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_harmonic"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.set_field("f_ana_sweep_from", FieldValue::Number(400.0));
    ws.set_field("f_ana_sweep_to", FieldValue::Number(800.0));
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let v: &ResponseValues = solution.as_response().unwrap();
    let room = v.room.unwrap();
    let far = v.displacement.value;
    let [below, above] = room.more(2);
    for side in [below, above] {
        assert!((side / far - 1.0).abs() < 0.01, "{side} for {far}");
    }
    let [left, right] = room.more(1);
    assert!(left.max(right) < 0.05 * far, "{left} {right} for {far}");
    let long = |b: [[f64; 3]; 2]| b[1][0] - b[0][0];
    assert!((long(room.still) - 120.0).abs() < 1e-9);
}
