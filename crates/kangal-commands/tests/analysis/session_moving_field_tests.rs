// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving Field in the window (docs/design/moving-fields.md): a block with
//! hardly a field that falls through nothing, so that its way is known.

use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::magnetic_tests::{block, pick, solved};
use crate::static_case_tests::accepted;

#[test]
fn a_weak_magnet_alone_falls_as_all_things_do() {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_moving_field"));
    ws.set_field("f_ana_moving_end", FieldValue::Number(0.02));
    ws.ok();
    accepted(&ws);
    // Neither a coil nor a magnet yet.
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    assert!(ws.run("ana_magnet"));
    pick(&mut ws, true);
    // So weak that what the mesh pulls by itself does not count.
    ws.set_field("f_ana_magnet_remanence", FieldValue::Number(1e-3));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_moving_body"));
    pick(&mut ws, true);
    crate::flow_tests::choose(&mut ws, "f_ana_mover_along", 2);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // 1 mm: sqrt(2 s / g), sqrt(2 s g).
    let lands = v.numbers["lands"][0];
    assert!((lands / 0.014_280_9 - 1.0).abs() < 5e-3, "{lands} s");
    let speed = v.numbers["lands_with"][0];
    assert!((speed / 140.05 - 1.0).abs() < 5e-3, "{speed} mm/s");
    // 20 x 20 x 10 mm of it.
    let mass = v.numbers["mass"][0];
    assert!((0.035..0.037).contains(&mass), "{mass} kg");
    assert!(v.numbers["heat"][0].abs() < 1e-3);
}
