// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values along the lines of a sketch and in round directions
//! (docs/design/analysis-results-kept.md, "Directions"), as a user works: a
//! steel cantilever of 120 by 20 by 10, read along the rectangle it was
//! drawn with.

use super::bars::{analysis_of, choose_row, clamp, push_down, Made};
use super::results_tests::{cells, number, set_choice};
use super::static_case_tests::{accepted, solve};
use crate::analysis::{Course, KeptResult, SystemAxes};
use crate::workspace::Workspace;

/// The second column of the table: the values.
fn values(ws: &Workspace) -> Vec<f64> {
    let rows = cells(ws, "f_ana_path_table");
    rows.iter().map(|r| number(&r[1])).collect()
}

#[test]
fn a_path_follows_the_sketch_and_the_directions_chosen() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    solve(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.studies[0].solution.as_ref().unwrap();
    let largest = solution.as_static().unwrap().max_displacement;

    assert!(ws.run("ana_path"));
    set_choice(&mut ws, "f_ana_show", "ana_show_displacement");
    set_choice(&mut ws, "f_ana_course", "ana_course_sketch");
    choose_row(&mut ws, "f_ana_path_sketch", 0);
    // The rectangle lies on the bottom of the bar and ends at its tip.
    let found = values(&ws).into_iter().fold(0.0, f64::max);
    assert!(
        (found - largest).abs() < 0.01 * largest,
        "{found} {largest}"
    );

    // Axial about X is along X.
    set_choice(&mut ws, "f_ana_show", "ana_show_xx");
    let along_x = values(&ws);
    set_choice(&mut ws, "f_ana_show", "ana_show_zz");
    set_choice(&mut ws, "f_ana_directions", "ana_dir_round_x");
    assert_eq!(values(&ws), along_x);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let KeptResult::Path(kept) = &a.studies[0].kept[0].what else {
        panic!("a path");
    };
    assert!(matches!(kept.course, Course::Sketch(_)));
    let round = SystemAxes {
        system: None,
        about: Some(0),
    };
    assert_eq!(kept.system, Some(round));
}
