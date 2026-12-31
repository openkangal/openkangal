// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solution Quality (docs/design/solution-quality.md) as a user works: the
//! clamped bar is judged; loads, reactions and energies balance; the stress
//! is highest at the border of the clamp, which is said; and Refine here
//! adds a finer region at the place chosen.

use super::bars::{analysis_of, choose_row, clamp, push_down, Made};
use super::static_case_tests::{accepted, solve};
use crate::common::studies::begin_study;
use crate::workspace::Workspace;

fn lines(ws: &Workspace, key: &'static str) -> Vec<String> {
    let rows = ws.list_rows(key);
    rows.into_iter().filter_map(|r| r.text).collect()
}

#[test]
fn a_clamped_bar_is_judged_and_refined_at_a_place() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert!(!ws.run("ana_solution_quality") || ws.active_id().is_none());
    solve(&mut ws);
    assert!(ws.run("ana_solution_quality"));
    assert_eq!(ws.error, None);
    let found = lines(&ws, "f_ana_findings");
    println!("{found:#?}\n{}", ws.field_text("f_ana_solution_verdict"));
    let good = |what: &str| {
        let row = found.iter().position(|l| l.contains(what));
        let row = row.unwrap_or_else(|| panic!("{what}"));
        ws.list_sign("f_ana_findings", row) == Some(crate::command::RowSign::Good)
    };
    assert!(good("Loads and reactions"));
    assert!(good("energy of the loads"));
    assert!(found.iter().any(|l| l.contains("border of a support")));
    assert!(!lines(&ws, "f_ana_next_steps").is_empty());

    choose_row(&mut ws, "f_ana_spots", 0);
    ws.press("f_ana_refine_here");
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let sizes = &a.meshes[0].local_sizes;
    assert_eq!(sizes.len(), 1);
    assert!(sizes[0].what.region.is_some() && sizes[0].what.size < 8.0);
    ws.ok();
    accepted(&ws);
}

/// A bar pressed by the temperatures of a heat case alone: its elements are
/// judged with the strain of these, so the energies agree and the error of an
/// even stress is nothing.
#[test]
fn a_warm_bar_that_cannot_grow_is_judged_with_its_warmth() {
    for made in [Made::OneBody, Made::TwoBodies] {
        let mut ws = super::heat_tests::bar_that_cannot_grow(made, true);
        solve(&mut ws);
        assert!(ws.run("ana_solution_quality"));
        assert_eq!(ws.error, None);
        let found = lines(&ws, "f_ana_findings");
        println!("{found:#?}");
        for what in ["estimated error", "energy of the loads"] {
            let row = found.iter().position(|l| l.contains(what));
            let row = row.unwrap_or_else(|| panic!("{what}: {found:?}"));
            let sign = ws.list_sign("f_ana_findings", row);
            assert_eq!(sign, Some(crate::command::RowSign::Good), "{what}");
        }
    }
}

#[test]
fn the_modes_of_a_clamped_bar_are_judged() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    assert!(ws.run("ana_solution_quality"));
    assert_eq!(ws.error, None);
    let modes = lines(&ws, "f_ana_judged_modes");
    println!("{modes:#?}\n{:#?}", lines(&ws, "f_ana_findings"));
    assert!(modes.len() >= 3);
    for mode in &modes {
        let cells: Vec<&str> = mode.split('\t').collect();
        let too_high: f64 = cells[2].parse().unwrap();
        let rest: f64 = cells[3].parse().unwrap();
        assert!(too_high < 5.0 && rest < 0.1, "{mode}");
    }
}
