// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values over Computations (docs/design/analysis-results-kept.md, "Over the
//! computations") in the window, on a steel bar held at one end.

use crate::bars::{analysis_of, choose_row, clamp, push_down, Made};
use crate::command::{FieldValue, FileRequest};
use crate::results_tests::cells;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;

const RUNS: &str = "f_ana_runs";

fn sized(ws: &mut Workspace, size: f64) {
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(size));
    ws.ok();
    accepted(ws);
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

#[test]
fn the_values_of_a_case_are_followed_over_its_computations() {
    let mut ws = analysis_of(Made::OneBody);
    // Nothing was computed yet, which is said.
    ws.run("ana_runs");
    assert_eq!(ws.active_id(), None);
    assert_eq!(ws.notice, Some("err_ana_no_runs"));
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    sized(&mut ws, 10.0);
    let first = solve(&mut ws);
    assert!(ws.run("ana_runs"));
    assert_eq!(cells(&ws, RUNS).len(), 1);
    assert!(!has(&ws, "f_ana_runs_curve"), "one point is no curve");
    ws.ok();

    // The same once more is no new computation; a finer mesh is one.
    solve(&mut ws);
    sized(&mut ws, 7.0);
    let second = solve(&mut ws);
    assert!(ws.run("ana_runs"));
    let table = cells(&ws, RUNS);
    assert_eq!(table.len(), 2, "{table:?}");
    assert!(has(&ws, "f_ana_runs_curve"));
    // The first value of a static case is its largest displacement.
    let part = 100.0 * (second.max_displacement / first.max_displacement - 1.0);
    let said = ws.field_text("f_ana_runs_change");
    assert!(
        said.contains(&format!("({part:+.1} %)")),
        "{said} for {part}"
    );
    ws.press("f_ana_runs_save");
    let Some(FileRequest::Export { extension, .. }) = ws.take_file_request() else {
        panic!("a file");
    };
    assert_eq!(extension, "csv");

    // One is forgotten; undo brings it back.
    choose_row(&mut ws, RUNS, 0);
    ws.press("f_ana_runs_forget");
    let left = cells(&ws, RUNS);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0][0], "2", "it keeps its number");
    ws.ok();
    assert!(ws.run("undo"));
    assert!(ws.run("ana_runs"));
    assert_eq!(cells(&ws, RUNS).len(), 2);
    ws.cancel();
}
