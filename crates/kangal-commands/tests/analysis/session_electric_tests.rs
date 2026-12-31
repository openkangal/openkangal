// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Field study in the window (docs/design/electro.md): a plate of
//! PTFE with a voltage between its faces, a capacitor.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::material::{apply, builtin, Target};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const SIDE: f64 = 40.0;
const THICK: f64 = 4.0;

fn plate(material: &str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let square = rectangle(DVec2::ZERO, DVec2::splat(SIDE));
    pad(&mut ws, false, square, THICK);
    let own = builtin(material).unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    ws
}

fn voltage(ws: &mut Workspace, z: f64, volts: f64) {
    assert!(ws.run("ana_electrode_voltage"));
    let up = if z > 0.0 { DVec3::Z } else { -DVec3::Z };
    click_at(ws, DVec3::new(0.5 * SIDE, 0.5 * SIDE, z), up);
    ws.set_field("f_ana_voltage", FieldValue::Number(volts));
    ws.ok();
    accepted(ws);
}

pub(super) fn solved(ws: &mut Workspace) -> FormValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// The plate with so many volts between its faces.
pub(super) fn between(volts: f64) -> Workspace {
    let mut ws = plate("PTFE");
    assert!(begin_study(&mut ws, "ana_case_electric"));
    ws.ok();
    accepted(&ws);
    voltage(&mut ws, 0.0, 0.0);
    voltage(&mut ws, THICK, volts);
    ws
}

/// `C = ε A / d`, and the field at the edges adds a little.
#[test]
fn a_plate_between_two_voltages_is_a_capacitor() {
    let mut ws = plate("PTFE");
    assert!(ws.disabled_reason("ana_electrode_voltage").is_some());
    assert!(begin_study(&mut ws, "ana_case_electric"));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    voltage(&mut ws, 0.0, 0.0);
    voltage(&mut ws, THICK, 1000.0);
    let v = solved(&mut ws);
    let plain = 8.854e-3 * 2.05 * SIDE * SIDE / THICK;
    let found = v.numbers["capacitance"][0];
    assert!(found > plain && found < 1.4 * plain, "{found} {plain}");
    // At 1000 V so many nC as there are pF, and what goes elsewhere.
    let FormCell::Number(charge) = v.tables["electrodes"][1][2] else {
        panic!("{:?}", v.tables["electrodes"]);
    };
    assert!(charge > 0.999 * found, "{charge}");
    let energy = v.numbers["energy"][0];
    assert!(energy > 0.0 && energy < 1e-3);
    assert!(v.numbers.contains_key("strength_used"));
    // A new study looks for the start of the air around as well: far above
    // these 1000 V, and at an insulator, whose sharp edges are left out.
    assert!(v.numbers["start_times"][0] > 2.0, "{:?}", v.said);
    assert_eq!(v.tables["gap_start"].len(), 1);

    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Electric Field.1");
    }
    assert_eq!(ws.list_rows("f_ana_electrode_table").len(), 2);
    assert!(!ws.field_text("ana_electric_strongest").is_empty());
    assert!(ws.preview.is_some());
    ws.cancel();
}

#[test]
fn a_material_without_a_permittivity_is_asked_for() {
    let mut ws = plate("Rubber");
    assert!(begin_study(&mut ws, "ana_case_electric"));
    ws.ok();
    accepted(&ws);
    voltage(&mut ws, 0.0, 0.0);
    voltage(&mut ws, THICK, 1000.0);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
}

/// A voltage that alternates: the loss tangent of the material makes heat,
/// or that of the values the insulator is given.
#[test]
fn an_insulator_loses_what_its_loss_tangent_says() {
    let mut ws = plate("PTFE");
    assert!(begin_study(&mut ws, "ana_case_electric"));
    crate::flow_tests::choose(&mut ws, "f_ana_electric_stands", 2);
    ws.set_field("f_ana_electric_frequency", FieldValue::Number(1e5));
    ws.ok();
    accepted(&ws);
    voltage(&mut ws, 0.0, 0.0);
    voltage(&mut ws, THICK, 1000.0);
    let v = solved(&mut ws);
    let power = |v: &FormValues, tangent: f64| {
        let farad = 1e-12 * v.numbers["capacitance"][0];
        std::f64::consts::TAU * 1e5 * farad * 1e6 * tangent
    };
    let heat = v.numbers["loss"][0];
    // A part of the field goes around the plate, where nothing is lost.
    let whole = power(&v, 2.8e-4);
    assert!(heat < whole && heat > 0.7 * whole, "{heat} of {whole} W");

    assert!(ws.run("ana_insulator_values"));
    click_at(&mut ws, DVec3::new(0.5 * SIDE, 0.5 * SIDE, THICK), DVec3::Z);
    ws.set_field("f_ana_insulator_loss", FieldValue::Number(2.8e-3));
    ws.ok();
    accepted(&ws);
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    let more = solved(&mut ws).numbers["loss"][0];
    assert!((more / heat - 10.0).abs() < 0.01, "{more} W after {heat} W");
}
