// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dies and Screws and Blown Sheet in the window (docs/design/dies.md), and a liquid that
//! follows its shear in a flow study.

use super::load_scatter_tests::{compute, values};
use crate::analysis::Medium;
use crate::bars::{analysis_of, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::flow_tests::choose;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn begun(command: &'static str, rows: &[(&'static str, usize)]) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, command));
    for (key, chosen) in rows {
        choose(&mut ws, key, *chosen);
    }
    ws
}

fn done(ws: &mut Workspace, set: &[(&'static str, f64)]) {
    for (key, value) in set {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(ws);
}

fn one(ws: &Workspace, id: &str) -> f64 {
    values(ws).numbers[id][0]
}

#[test]
fn a_round_bore_loses_what_the_formula_says() {
    // 10 mm across and 40 mm long, 20 cm³/s of K = 20 000 Pa sⁿ, n = 0.4.
    let mut ws = begun("ana_case_dies", &[]);
    done(&mut ws, &[]);
    compute(&mut ws);
    assert!((one(&ws, "pressure") / (4.572_717 * 40.0 / 60.0) - 1.0).abs() < 1e-5);
    assert_eq!(values(&ws).charts["loss"][0].1.len(), 24);
}

#[test]
fn outlets_share_a_measured_melt() {
    let mut ws = begun(
        "ana_case_dies",
        &[("f_ana_dies_what", 1), ("f_ana_flow_shear", 2)],
    );
    done(&mut ws, &[("f_ana_dies_flow", 3.0)]);
    assert!(ws.run("ana_die_outlets"));
    ws.set_field_text("f_ana_die_outlet_rows", "2 0 10; 3 0 20; 4 0 20");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_measured_flow"));
    // 20 000 g^0.4 at 1, 32 and 1024 1/s.
    let points = "1 20000; 32 80000; 1024 320000";
    ws.set_field_text("f_ana_measured_flow_rows", points);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    assert!((one(&ws, "exponent") - 0.4).abs() < 1e-9);
    assert!((one(&ws, "pressure") - 4.779_144).abs() < 1e-4);
    assert_eq!(values(&ws).tables["outlets"].len(), 3);
}

#[test]
fn a_screw_and_a_thread_give_their_numbers() {
    let mut ws = begun("ana_case_dies", &[("f_ana_dies_what", 2)]);
    done(&mut ws, &[("f_ana_dies_thick", 1000.0)]);
    compute(&mut ws);
    // 40 mm long where the known one has 600.
    assert!((one(&ws, "highest") - 236.967_624 / 15.0).abs() < 1e-3);
    let mut ws = begun("ana_case_dies", &[("f_ana_dies_what", 3)]);
    done(
        &mut ws,
        &[("f_ana_dies_thick", 1000.0), ("f_ana_dies_flow", 0.01)],
    );
    compute(&mut ws);
    assert!((one(&ws, "force") / (6.907_755e-5 * 25.0) - 1.0).abs() < 1e-5);
}

#[test]
fn a_cone_and_a_balloon() {
    let mut ws = begun("ana_case_blown_sheet", &[]);
    done(&mut ws, &[]);
    compute(&mut ws);
    // At a tenth of the mouth of a cone of 30 degrees.
    assert!((one(&ws, "thinnest") - 0.075).abs() < 1e-9);
    let mut ws = begun("ana_case_blown_sheet", &[("f_ana_blown_into", 2)]);
    done(&mut ws, &[]);
    compute(&mut ws);
    assert!((one(&ws, "pressure") - 0.011_025).abs() < 1e-9);
    assert!((one(&ws, "highest_at") - 1.476_070).abs() < 1e-4);
}

/// The law of a liquid stands in the dialog of a flow study once its values are typed.
#[test]
fn a_flow_study_takes_a_law_of_the_shear() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    choose(&mut ws, "f_ana_medium", Medium::KEYS.len() - 1);
    choose(&mut ws, "f_ana_flow_shear", 1);
    ws.set_field("f_ana_shear_exponent", FieldValue::Number(0.6));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(has(&ws, "f_ana_shear_yields") && !has(&ws, "f_ana_fluid_viscosity"));
    choose(&mut ws, "f_ana_flow_shear", 0);
    assert!(has(&ws, "f_ana_fluid_viscosity"));
}
