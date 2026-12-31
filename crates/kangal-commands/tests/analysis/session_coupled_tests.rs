// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies with several fields in one element, in the window
//! (docs/design/coupled-fields.md): a block as ceramic, as wet ground and as
//! plastic in water.

use crate::analysis::FormValues;
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::magnetic_tests::{block, pick, solved, HIGH, SIDE};
use crate::material::{apply, builtin, Target};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

fn started(case: &str) -> Workspace {
    let mut ws = block("Steel S235");
    assert!(begin_study(&mut ws, case));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    ws
}

/// A load on an end of the block with these values.
fn load(ws: &mut Workspace, id: &str, top: bool, values: &[(&str, f64)]) {
    assert!(ws.run(id), "{id}");
    pick(ws, top);
    for (key, v) in values {
        ws.set_field(key, FieldValue::Number(*v));
    }
    ws.ok();
    accepted(ws);
}

fn near(v: &FormValues, id: &str, want: f64, part: f64) {
    let got = v.numbers[id][0];
    assert!((got / want - 1.0).abs() < part, "{id}: {got} for {want}");
}

#[test]
fn a_free_ceramic_has_the_capacitance_of_its_free_permittivity() {
    let mut ws = started("ana_case_piezo");
    load(&mut ws, "ana_ceramic_values", true, &[]);
    let volts = "f_ana_electrode_voltage";
    load(&mut ws, "ana_piezo_electrode", false, &[(volts, 0.0)]);
    load(&mut ws, "ana_piezo_electrode", true, &[(volts, 100.0)]);
    let v = solved(&mut ws);
    let pico = 1103.0 * 8.854_187_8e-3 * SIDE * SIDE / HIGH;
    near(&v, "capacitance", pico, 1e-4);
    near(&v, "strongest", 0.01, 1e-4);
    assert!(v.numbers["stress"][0] < 1e-3 && v.numbers["moved"][0] > 0.0);
    assert_eq!(v.tables["electrodes"].len(), 2);
}

#[test]
fn wet_ground_between_walls_settles_by_its_stiffness() {
    let mut ws = started("ana_case_settling");
    load(
        &mut ws,
        "ana_wet_ground",
        true,
        &[("f_ana_wet_young", 10.0), ("f_ana_wet_lets", 1e-3)],
    );
    load(&mut ws, "ana_drained_faces", true, &[]);
    load(&mut ws, "ana_pressure", true, &[("f_ana_pressure", 0.1)]);
    assert!(ws.run("ana_slider"));
    pick(&mut ws, false);
    let (half, high) = (0.5 * SIDE, 0.5 * HIGH);
    for (at, way) in [
        (DVec3::new(0.0, half, high), -DVec3::X),
        (DVec3::new(SIDE, half, high), DVec3::X),
        (DVec3::new(half, 0.0, high), -DVec3::Y),
        (DVec3::new(half, SIDE, high), DVec3::Y),
    ] {
        click_at(&mut ws, at, way);
    }
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // q H / M, M = E (1 - nu) / ((1 + nu) (1 - 2 nu)).
    let stiff = 10.0 * 0.7 / (1.3 * 0.4);
    near(&v, "settled", 0.1 * HIGH / stiff, 1e-3);
    assert!(v.numbers["water"][0].abs() < 1e-4);
    assert_eq!(v.charts["settled"].len(), 1);
}

#[test]
fn a_plate_takes_water_up_through_both_faces() {
    // A slim column, so that elements much smaller than the 1.6 mm the water
    // comes in are still few. Its sides are dry: the height alone counts.
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::splat(4.0)),
        HIGH,
    );
    let own = builtin("Steel S235").unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(0.8));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_moisture"));
    ws.ok();
    accepted(&ws);
    // As the 2 mm plate with 1e-6 mm²/s after 1e5 s.
    let spreads = 1e-6 * (HIGH / 2.0).powi(2) * 1e5 / 2_592_000.0;
    let ends = [(HIGH, DVec3::Z), (0.0, -DVec3::Z)];
    let mut on = |id: &str, (z, way): (f64, DVec3), values: &[(&str, f64)]| {
        assert!(ws.run(id), "{id}");
        click_at(&mut ws, DVec3::new(2.0, 2.0, z), way);
        for (key, v) in values {
            ws.set_field(key, FieldValue::Number(*v));
        }
        ws.ok();
        accepted(&ws);
    };
    let values = [("f_ana_moisture_spreads", spreads)];
    on("ana_moisture_values", ends[0], &values);
    on("ana_wet_faces", ends[0], &[]);
    on("ana_wet_faces", ends[1], &[]);
    let v = solved(&mut ws);
    near(&v, "taken", 0.356_823_4, 0.05);
    assert!(v.numbers["stress"][0] > 0.0);
    assert_eq!(v.charts["taken"][0].1.len(), 41);
}
