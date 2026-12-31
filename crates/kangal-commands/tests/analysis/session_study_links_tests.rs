// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links between studies in the window (docs/design/study-kinds.md,
//! "Feeds"): a study made from the result of another, what the tree says of
//! it, and Compute that runs only what changed.

use super::static_case_tests::{accepted, bracket_and_analysis, set_up, solve, tree_row};
use crate::analysis_state::{status, Status};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use crate::RowMark;

/// The study in the row `text` of the tree becomes the current one.
fn go_to(ws: &mut Workspace, text: &str) {
    let row = tree_row(ws, text).item.expect("an item");
    ws.click(row, false);
}

/// A solved case goes on into a new one: the link is made by itself, both
/// rows tell of it, a change of the first is seen in the second, and one
/// Compute runs both, but leaves alone what did not change.
#[test]
fn a_study_takes_over_the_result_of_another() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let first = ws.current_study().unwrap();
    solve(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_static"));
    ws.ok();
    accepted(&ws);
    // From the first one, not from all there are.
    go_to(&mut ws, "Static.1");
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Load Combination");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_case_combined"));
    ws.ok();
    accepted(&ws);
    // The new one is current, though the row of the first is selected.
    let sum = ws.current_study().unwrap();
    assert!(tree_row(&ws, "Load Combination.1").current);
    let a = ws.cx.doc.analysis().unwrap();
    let inputs = &a.study(sum).unwrap().inputs;
    assert_eq!(inputs.len(), 1);
    assert_eq!((inputs[0].from, inputs[0].factor), (first, 1.0));
    let note = tree_row(&ws, "Static.1").note.unwrap_or_default();
    assert!(note.contains("Load Combination.1"), "{note}");
    solve(&mut ws);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    // A change of the first: the sum waits for it, and says so.
    go_to(&mut ws, "Pressure.1");
    assert!(ws.run("ana_edit"));
    ws.set_field("f_ana_pressure", FieldValue::Number(0.7));
    ws.ok();
    accepted(&ws);
    let of = |id| {
        let a = ws.cx.doc.analysis().unwrap();
        status(a, a.study(id).unwrap(), &ws.cx.analysis)
    };
    assert!(of(sum).waits(), "{:?}", of(sum));
    let input = tree_row(&ws, "1 \u{d7} Static.1");
    assert_eq!(input.mark, RowMark::OutOfDate);
    // Compute on the sum makes both new.
    go_to(&mut ws, "Load Combination.1");
    let v = solve(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let all = [first, sum].map(|id| status(a, a.study(id).unwrap(), &ws.cx.analysis));
    assert_eq!(all, [Status::UpToDate, Status::UpToDate]);
    let own = a.study(first).unwrap().solution.as_ref().unwrap();
    let own = own.as_static().unwrap();
    assert!((v.max_displacement / own.max_displacement - 1.0).abs() < 1e-9);
}

/// A study whose result goes into another is not offered that one's.
#[test]
fn links_in_a_circle_are_not_offered() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    for _ in 0..2 {
        assert!(ws.run("ana_case_combined"));
        ws.set_field("f_ana_factor", FieldValue::Number(1.0));
        ws.ok();
        accepted(&ws);
    }
    // The second took the first case alone; it may take the first sum too.
    go_to(&mut ws, "Load Combination.2");
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.list_rows("f_ana_parts").len(), 2);
    let chosen = FieldValue::List {
        rows: 2,
        selected: Some(1),
    };
    ws.set_field("f_ana_parts", chosen);
    ws.set_field("f_ana_factor", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    go_to(&mut ws, "Load Combination.1");
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.list_rows("f_ana_parts").len(), 1);
    ws.cancel();
}
