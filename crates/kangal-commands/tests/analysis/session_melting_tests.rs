// SPDX-License-Identifier: AGPL-3.0-or-later
//! Melting and Sintering in the window (docs/design/melting-and-sintering.md).

use crate::analysis::FormValues;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::fatigue_tests::{edit, material};
use crate::results_tests::set_choice;
use crate::rings::{number, solved};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

const WHAT: &str = "f_ana_melting_what";

fn of(v: &FormValues, id: &str) -> f64 {
    v.numbers[id][0]
}

/// The case, its dialog open, set to work out `what`.
fn begun(what: &'static str) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, "Steel");
    assert!(begin_study(&mut ws, "ana_case_melting"));
    set_choice(&mut ws, WHAT, what);
    ws
}

fn done(mut ws: Workspace) -> (Workspace, FormValues) {
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    (ws, v)
}

/// More power that stays melts more; tracks too far apart are told.
#[test]
fn a_beam_melts_a_track() {
    let mut ws = begun("ana_melting_pool");
    set_choice(&mut ws, "f_ana_melting_melts_by", "ana_melting_by_typed");
    let (mut ws, v) = done(ws);
    let width = of(&v, "width");
    assert!(width > 0.02 && width < 1.0, "{width}");
    assert!(of(&v, "behind") > of(&v, "depth"));
    assert_eq!(v.tables["stays"].len(), 3);
    let line = &v.charts["pool"][0].1;
    assert!(line.windows(2).all(|w| w[0][0] <= w[1][0]));
    edit(&mut ws);
    number(&mut ws, "f_ana_melting_stays", 80.0);
    ws.set_field("f_ana_melting_apart", FieldValue::Length(5.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!(of(&v, "width") > width && of(&v, "filled") > 1.0);
}

/// The material does not say when it melts, so the case has no result.
#[test]
fn a_metal_that_does_not_say_when_it_melts_is_refused() {
    let mut ws = begun("ana_melting_pool");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}

#[test]
fn a_layer_cools_and_two_metals_bow() {
    let (mut ws, v) = done(begun("ana_melting_bed"));
    let [after, holding] = ["after", "holding"].map(|id| of(&v, id));
    assert!(
        after > 873.15 && after < 1273.15 && holding > 0.0,
        "{after}"
    );
    edit(&mut ws);
    set_choice(&mut ws, WHAT, "ana_melting_strip");
    let (_, v) = done(ws);
    assert!(of(&v, "rise") > 0.0 && v.tables["stress"].len() == 4);
}

/// Held at one temperature it is the closed answer; a table that only gets
/// there in the end leaves it less dense.
#[test]
fn powder_gets_dense_in_the_oven() {
    let mut ws = begun("ana_melting_oven");
    ws.set_field("f_ana_melting_span", FieldValue::Length(40.0));
    let (mut ws, v) = done(ws);
    assert!((of(&v, "solid") - 79.852_515).abs() < 1e-3);
    assert!((of(&v, "shrinks") - 9.088_069).abs() < 1e-3);
    assert!(of(&v, "sag") > 0.0);
    edit(&mut ws);
    number(&mut ws, "f_ana_melting_energy", 300.0);
    set_choice(&mut ws, "f_ana_melting_course", "ana_melting_table");
    ws.set_field_text("f_ana_course_sinter", "0 20; 1 1350");
    let (_, v) = done(ws);
    let solid = of(&v, "solid");
    assert!(solid > 60.0 && solid < 75.0, "{solid}");
}
