// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and Structure study in the window (docs/design/flow-structure.md): a thin pipe
//! with oil in it.

use crate::analysis::Weight;
use crate::analysis_state::Status;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::plates::pad_of;
use crate::common::studies::begin_study;
use crate::flow_tests::{choose, number, put};
use crate::rings::solved;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LENGTH: f64 = 60.0;

fn count(ws: &mut Workspace, key: &'static str, value: i64) {
    let FieldValue::Integer { min, max, .. } = crate::common::plates::field(ws, key) else {
        panic!("{key} is no count");
    };
    let value = value.try_into().unwrap();
    ws.set_field(key, FieldValue::Integer { value, min, max });
}

/// A square bar of 20 mm with a bore of 10 mm, as soft as rubber.
fn pipe() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let bore = Some((DVec2::new(10.0, 10.0), 5.0));
    pad_of(&mut ws, 20.0, 20.0, LENGTH, bore);
    steel(&mut ws);
    assert!(ws.run("new_analysis"));
    crate::common::studies::begin_with_static_case(&mut ws);
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_flow_structure"));
    choose(&mut ws, "f_ana_passage_fluid", 2);
    number(&mut ws, "f_ana_fluid_density", 870.0);
    number(&mut ws, "f_ana_fluid_viscosity", 50.0);
    choose(&mut ws, "f_ana_flow_cells", 0);
    count(&mut ws, "f_ana_fsi_rounds", 6);
    ws.ok();
    accepted(&ws);
    ws
}

#[test]
fn oil_in_a_pipe_that_can_bend() {
    let mut ws = pipe();
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    // It must be held.
    assert!(!missing.is_empty());
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 30.0), DVec3::NEG_X);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    println!("{v:?}");
    assert_eq!(v.said[0].weight, Weight::Good);
    let n = |id: &str| v.numbers[id][0];
    // Steel does not give way: the plain flow.
    assert!((n("loss") / n("loss_stiff") - 1.0).abs() < 1e-3);
    let through = 60_000.0 * std::f64::consts::PI / 4.0 * 1e-4;
    assert!((n("flow") / through - 1.0).abs() < 0.03, "{}", n("flow"));
    assert!(n("max_displacement") > 0.0 && n("max_displacement") < 1e-3);
    assert!(!v.tables["against"].is_empty() && !v.tables["rounds"].is_empty());
    // The pictures: the part and the room.
    assert!(ws.run("ana_results"));
    for shown in ["ana_show_speed", "ana_show_flow_pressure"] {
        let FieldValue::Choice { options, .. } = crate::common::plates::field(&ws, "f_ana_show")
        else {
            panic!("what is shown is no choice");
        };
        let selected = options.iter().position(|o| *o == shown).unwrap();
        choose(&mut ws, "f_ana_show", selected);
        assert!(ws.preview.is_some(), "{shown}");
    }
    ws.cancel();
}
