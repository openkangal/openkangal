// SPDX-License-Identifier: AGPL-3.0-or-later
//! The range of a Harmonic Response study taken from the natural frequencies
//! found (docs/design/response-cases.md).

use crate::analysis::{StudyKind, Sweep};
use crate::bars::{analysis_of, clamp, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;

const FOUND: &str = "f_ana_sweep_found";

/// The natural frequencies of a steel bar held at one end, when `modes` are
/// asked for.
fn found(ws: &mut Workspace, modes: u32) -> Vec<f64> {
    assert!(begin_study(ws, "ana_case_frequency"));
    choose(ws, "f_ana_copy", "Static.1");
    let max = 100;
    let value = modes.into();
    ws.set_field("f_ana_modes", FieldValue::Integer { value, min: 1, max });
    ws.ok();
    accepted(ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let modes = &solution.as_frequency().unwrap().modes;
    modes.iter().map(|m| m.frequency).collect()
}

fn sweep(ws: &Workspace) -> Sweep {
    let a = ws.cx.doc.analysis().unwrap();
    match a.study(ws.current_study().unwrap()).unwrap().kind {
        StudyKind::Harmonic(s) => s,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_range_reaches_the_highest_motion_over_one_and_a_half() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    let found = found(&mut ws, 6);
    assert!(begin_study(&mut ws, "ana_case_harmonic"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.press(FOUND);
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    let own = sweep(&ws);
    let highest = found.last().unwrap();
    assert_eq!(own.from, 0.0);
    assert!((own.to * 1.5 / highest - 1.0).abs() < 1e-5, "{}", own.to);
    assert!(found[0] < own.to);
}

/// One motion does not say how far to go: it is told, and nothing changes.
#[test]
fn a_range_needs_more_than_the_first_motion() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_harmonic"));
    ws.press(FOUND);
    assert_eq!(ws.error, Some("err_ana_sweep_found_none"));
    ws.cancel();
    found(&mut ws, 1);
    assert!(begin_study(&mut ws, "ana_case_harmonic"));
    ws.press(FOUND);
    assert_eq!(ws.error, Some("err_ana_sweep_found_few"));
    ws.ok();
    accepted(&ws);
    assert_eq!([sweep(&ws).from, sweep(&ws).to], [10.0, 2000.0]);
}
