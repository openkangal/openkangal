// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Layers, Light Guide, Grating Orders and Bent Light Path in the window
//! (docs/design/light-waves.md, docs/design/bent-light.md).

use super::heat_tests::ENDS;
use super::load_scatter_tests::{compute, values};
use crate::analysis::FormCell;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::flow_tests::choose;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

/// An analysis of nothing with a study of `command`.
fn alone(command: &'static str, set: &[(&'static str, f64)]) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, command));
    for (key, value) in set {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(&ws);
    ws
}

/// 1.38 a quarter, 2.05 half and 1.62 a quarter of 550 nm on glass of 1.52.
#[test]
fn three_layers_on_glass() {
    let mut ws = alone("ana_case_light_layers", &[]);
    assert!(ws.run("ana_thin_layers"));
    let rows = "1.38 0 99.637681; 2.05 0 134.146341; 1.62 0 84.876543";
    ws.set_field_text("f_ana_thin_rows", rows);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("reflected") - 0.239_838).abs() < 1e-4, "{v:?}");
    assert!((one("reflected") + one("passed") - 100.0).abs() < 1e-9);
    assert_eq!(v.tables["layers"].len(), 3);
    assert_eq!(v.charts["colours"].len(), 2);
}

#[test]
fn a_fibre_and_a_layer_carry_light() {
    let mut ws = alone("ana_case_light_guide", &[]);
    compute(&mut ws);
    let v = values(&ws);
    assert_eq!(v.numbers["waves"][0], 1.0);
    assert!((v.numbers["index"][0] - 1.447_308_04).abs() < 1e-7);

    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_light_guide"));
    choose(&mut ws, "f_ana_guide_kind", 1);
    ws.set_field("f_ana_light_main", FieldValue::Number(1000.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_thin_layers"));
    ws.set_field_text("f_ana_thin_rows", "1.5 0 2000");
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    assert_eq!(v.numbers["waves"][0], 4.0);
    assert!((v.numbers["index"][0] - 1.489_780_61).abs() < 1e-7);
}

/// Bars of glass on glass: all light is somewhere.
#[test]
fn grooves_share_the_light() {
    let mut ws = alone("ana_case_light_grating", &[]);
    compute(&mut ws);
    let v = values(&ws);
    assert!(v.numbers["taken"][0].abs() < 1e-6);
    assert!(v.numbers["on"][0] > 1.0 && v.numbers["sure"][0] < 0.5);
    // 0 and both first orders in air, two on each side in glass.
    assert_eq!(v.tables["orders"].len(), 5);
}

/// A bar of glass of the index 1.5 with light along it; its far end lets
/// light out or, as a mirror, sends it home.
fn bar(mirror: bool) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_light_bent"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_light_in"));
    click_at(&mut ws, ENDS[0].0, ENDS[0].1);
    ws.set_field("f_ana_light_width", FieldValue::Number(4.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_light_glass"));
    click_at(&mut ws, ENDS[0].0, ENDS[0].1);
    // By its numbers: 1.5 as they stand.
    choose(&mut ws, "f_ana_light_glass", 1);
    ws.set_field("f_ana_light_abbe", FieldValue::Number(1000.0));
    ws.ok();
    accepted(&ws);
    if mirror {
        assert!(ws.run("ana_light_finish"));
        click_at(&mut ws, ENDS[1].0, ENDS[1].1);
        ws.ok();
        accepted(&ws);
    }
    ws
}

#[test]
fn light_goes_along_a_bar_and_home_again() {
    let mut ws = bar(false);
    compute(&mut ws);
    let v = values(&ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("way") / (1.5 * LENGTH) - 1.0).abs() < 1e-3, "{v:?}");
    assert!(one("beam_turned").abs() < 1e-9 && one("astray") == 0.0);
    assert!((one("passes") - 100.0 * 0.96 * 0.96).abs() < 0.01);
    assert_eq!((v.tables["faces"].len(), v.tables["ghosts"].len()), (2, 1));
    let FormCell::Number(share) = v.tables["ghosts"][0][2] else {
        panic!("a ghost has light");
    };
    assert!((share - 0.16).abs() < 1e-3, "{share}");

    let mut ws = bar(true);
    compute(&mut ws);
    let v = values(&ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("way") / (3.0 * LENGTH) - 1.0).abs() < 1e-3);
    assert!((one("beam_turned") - std::f64::consts::PI).abs() < 1e-9);
    assert!((one("passes") - 100.0 * 0.96 * 0.96 * 0.9).abs() < 0.01);
    assert_eq!(v.tables["faces"].len(), 3);
}
