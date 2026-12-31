// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Compute tells before it computes (docs/design/told-before.md): the
//! time from earlier runs, and the doubts, on a steel bar of 20 by 10 by 120.

use crate::bars::{analysis_of, choose_row, clamp, press, push_down, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_cmd_analysis::worked_out::made;

const NOTES: &str = "f_ana_notes";

fn notes(ws: &Workspace) -> Vec<String> {
    let rows = ws.list_rows(NOTES).into_iter();
    rows.filter_map(|r| r.text).collect()
}

/// The notes and what it will take, with Compute open.
fn told(ws: &mut Workspace) -> (Vec<String>, String) {
    assert!(ws.run("ana_compute"));
    let texts = (notes(ws), ws.field_text("f_ana_told"));
    ws.cancel();
    texts
}

fn has(all: &[String], what: &str) -> bool {
    all.iter().any(|t| t.contains(what))
}

#[test]
fn the_time_is_told_once_one_was_computed() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let (_, before) = told(&mut ws);
    assert!(
        before.contains("elements") && before.contains("once a study"),
        "{before}"
    );
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    push_down(&mut ws, 50.0);
    let (_, after) = told(&mut ws);
    assert!(after.contains("after 1 runs of this kind"), "{after}");
    // Kept as text, read again, and wiped in the window of the list.
    let kept = ws.cx.runs.list().past.take_change().expect("a run");
    assert!(kept.contains("ana_case_static"), "{kept}");
    assert!(ws.run("ana_run_list"));
    ws.press("f_run_list_forget");
    ws.ok();
    assert!(ws.cx.runs.list().past.is_empty());
    let (_, again) = told(&mut ws);
    assert!(again.contains("once a study"), "{again}");
}

/// A slider at the end leaves the bar free to move across and to turn about
/// itself.
#[test]
fn a_part_that_is_not_held_is_told_first() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_slider"));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    push_down(&mut ws, 100.0);
    let (all, _) = told(&mut ws);
    assert!(all[0].contains("free to move; ways left: 3"), "{all:?}");
    // Its window opens from the row.
    assert!(ws.run("ana_compute"));
    ws.press("f_ana_mend");
    assert_eq!(ws.active_id(), Some("ana_compute"), "no row is chosen");
    choose_row(&mut ws, NOTES, 0);
    ws.press("f_ana_mend");
    assert_eq!(ws.active_id(), Some("ana_slider"));
}

/// 100 kN on 200 mm2 are 500 MPa, more than structural steel bears; 10 kN
/// are 50 MPa.
#[test]
fn a_force_past_the_yield_strength_is_told() {
    for (force, yields) in [(100_000.0, true), (10_000.0, false)] {
        let mut ws = analysis_of(Made::OneBody);
        clamp(&mut ws);
        press(&mut ws, force);
        let (all, _) = told(&mut ws);
        assert_eq!(has(&all, "yields at"), yields, "{force}: {all:?}");
        assert_eq!(has(&all, "500"), yields, "{all:?}");
    }
}

#[test]
fn forces_that_cancel_and_one_that_is_lost_are_told() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    assert!(!has(&told(&mut ws).0, "add up to nothing"));
    press(&mut ws, -1000.0);
    assert!(has(&told(&mut ws).0, "add up to nothing"));
    push_down(&mut ws, 1e-4);
    let (all, _) = told(&mut ws);
    assert!(has(&all, "less than a millionth"), "{all:?}");
}

/// Elements of 8 mm in a wall of 10 mm; with elements of 4 mm two go across.
#[test]
fn a_wall_with_one_element_across_is_told() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert!(has(&told(&mut ws).0, "thinnest wall"));
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    assert!(!has(&told(&mut ws).0, "thinnest wall"));
}

/// About how many elements there will be and the thinnest wall take most of a
/// minute on a wheel with blades. The window opens without them, they are worked
/// out once beside it, and again only for another solid or other sizes.
#[test]
fn what_takes_long_is_worked_out_once_and_beside_the_window() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    ws.set_previews_later(true);
    let before = made();
    assert!(ws.run("ana_compute"));
    assert_eq!(ws.field_text("f_ana_told"), "counting...");
    assert!(!has(&notes(&ws), "thinnest wall"));
    assert_eq!(made(), before);
    ws.finish_preview();
    // The wall alone: the Mesh dialog has counted the elements of these sizes, and
    // the time and the doubt that they are too many ask for the same number.
    assert_eq!(made() - before, 1);
    let first = (notes(&ws), ws.field_text("f_ana_told"));
    assert!(has(&first.0, "thinnest wall"), "{first:?}");
    assert!(first.1.contains("elements"), "{first:?}");
    ws.cancel();
    // As told where nothing is done beside the window.
    ws.set_previews_later(false);
    assert_eq!(told(&mut ws), first);
    // Another load changes neither the solid nor the sizes.
    push_down(&mut ws, 50.0);
    assert_eq!(told(&mut ws).1, first.1);
    assert_eq!(made() - before, 1);
    // Sizes no window has asked for: the elements once, the wall is known.
    ws.cx.doc.analysis_mut().unwrap().meshes[0].size = Some(7.0);
    let (all, _) = told(&mut ws);
    assert!(has(&all, "thinnest wall"), "{all:?}");
    assert_eq!(made() - before, 2);
}

/// The longest time of one of the list is a setting; 0 is none.
#[test]
fn the_longest_time_is_set_in_the_window_of_the_list() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_run_list"));
    for (value, longest) in [(90, Some(90)), (0, None)] {
        let minutes = FieldValue::Integer {
            value,
            min: 0,
            max: 100,
        };
        ws.set_field("f_run_list_longest", minutes);
        assert_eq!(ws.cx.runs.list().rules.longest, longest);
    }
}
