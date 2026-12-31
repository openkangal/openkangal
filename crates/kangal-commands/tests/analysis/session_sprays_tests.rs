// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains and drops that act on the flow and its walls (docs/design/flow-sprays.md) in the
//! window: sand in the bore of a block, and water sprayed into the air around it.

use crate::analysis::{FlowHeat, GrainAtWall, Medium, Toward};
use crate::command::FieldValue;
use crate::common::plates::field;
use crate::common::studies::begin_study;
use crate::flow_tests::{block, choose, computed, number, put};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

const ACTS: &str = "f_ana_grain_acts";

fn switch(ws: &mut Workspace, key: &'static str, on: bool) {
    ws.set_field(key, FieldValue::Bool(on));
}

/// As much fine sand as air by weight wears the bore, and is told with the hardness of the wall.
/// The grains are 10 µm: only the eddies throw them at the wall, and in the 3 ms they are in the
/// bore grains of 50 µm, which need 20 ms to follow the air, fly almost straight through.
#[test]
fn sand_wears_a_bore() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    choose(&mut ws, "f_ana_medium", Medium::Air.index());
    choose(&mut ws, "f_ana_flow_cells", 0);
    switch(&mut ws, "f_ana_grains", true);
    number(&mut ws, "f_ana_grain_diameter", 10.0);
    choose(&mut ws, "f_ana_grain_at_walls", 1);
    switch(&mut ws, ACTS, true);
    number(&mut ws, "f_ana_grain_amount", 1.0);
    switch(&mut ws, "f_ana_grain_pushes", false);
    switch(&mut ws, "f_ana_grain_wears", true);
    number(&mut ws, "f_ana_grain_constant", 65.0);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 20.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let v = computed(&mut ws);
    let done = v.grains.as_ref().unwrap().done.unwrap();
    assert!((done.amount / v.mass_rate() - 1.0).abs() < 0.05, "{done:?}");
    let worn = done.worn.unwrap();
    assert!(worn.deepest > 0.0 && worn.volume > 0.0 && worn.hardness == 1.53);
    assert!(done.film.is_none() && done.vapour == 0.0);
    let said = ws.field_text("f_ana_spray_worn");
    assert!(said.contains("1.53 GPa"), "{said}");
}

/// Water sprayed off the end of the block dries in the air that passes, and cools it.
#[test]
fn a_spray_dries_and_cools_the_air() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_around"));
    choose(&mut ws, "f_ana_medium", Medium::Air.index());
    number(&mut ws, "f_ana_stream_speed", 2.0);
    choose(&mut ws, "f_ana_toward", Toward::X.index());
    choose(&mut ws, "f_ana_flow_cells", 0);
    switch(&mut ws, "f_ana_grains", true);
    switch(&mut ws, ACTS, true);
    switch(&mut ws, "f_ana_grain_drops", true);
    // The sand has become water, and dries only where there is heat.
    assert_eq!(field(&ws, "f_ana_grain_density"), FieldValue::Number(997.0));
    let shown = |ws: &Workspace| {
        let rows = ws.dialog().unwrap();
        rows.iter().any(|f| f.key == "f_ana_drop_dries")
    };
    assert!(!shown(&ws));
    choose(&mut ws, "f_ana_flow_heat", FlowHeat::Carried as usize);
    assert!(shown(&ws));
    switch(&mut ws, "f_ana_drop_dries", true);
    ws.ok();
    accepted(&ws);
    put(
        &mut ws,
        "ana_spray_nozzle",
        1,
        &[("f_ana_nozzle_speed", 5.0), ("f_ana_nozzle_rate", 1e-5)],
    );
    let v = computed(&mut ws);
    let grains = v.grains.as_ref().unwrap();
    let done = grains.done.unwrap();
    assert!((done.amount / 1e-5 - 1.0).abs() < 1e-6, "{done:?}");
    assert!(done.vapour > 0.0 && done.vapour < 1e-5 && done.heat < 0.0);
    assert!(
        (done.vapour / 1e-5 - grains.dried).abs() < 1e-6,
        "{grains:?}"
    );
    assert!(done.push[2] > 0.0, "it blows the air along");
}

/// Only drops make a film; the row of the wall brings its two numbers.
#[test]
fn a_wetted_wall_asks_for_its_numbers() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    switch(&mut ws, "f_ana_grains", true);
    let wets = GrainAtWall::KEYS.len() - 1;
    choose(&mut ws, "f_ana_grain_at_walls", wets);
    number(&mut ws, "f_ana_grain_thrown", 0.25);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 2.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let study = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.study(study).unwrap().kind.flowing().unwrap();
    let GrainAtWall::Wets { splashes, thrown } = own.grains.unwrap().at_walls else {
        panic!("{own:?}")
    };
    assert_eq!([splashes, thrown], [GrainAtWall::SPLASH[0], 0.25]);
}
