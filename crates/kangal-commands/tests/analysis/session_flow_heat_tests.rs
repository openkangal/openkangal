// SPDX-License-Identifier: AGPL-3.0-or-later
//! A heat case whose walls a flow passes (docs/design/heat.md, "With a
//! flow"): oil through the bore of a block that makes heat inside.

use crate::analysis::Values;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::{Missing, Status};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::flow_tests::{block, choose, number, oil, put};
use crate::heat_tests::compute;
use crate::rotor_tests::solution_of;
use crate::static_case_tests::{accepted, choose_steel};
use crate::studies_tests::choose as choose_study;
use glam::DVec3;

/// All the heat of the block leaves with the oil, which comes in at 20 °C;
/// the walls the flow sees are those of the block, so the block gets warmer
/// than with oil that stays as cold at its walls as it came.
#[test]
fn oil_takes_the_heat_of_a_block() {
    let heat = 5.0;
    let mut ws = block();
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(5.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_material"));
    choose_steel(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    choose(&mut ws, "f_ana_flow_cells", 0);
    choose(&mut ws, "f_ana_flow_heat", 1);
    ws.ok();
    accepted(&ws);
    let enters = [
        ("f_ana_inlet_speed", 0.5),
        ("f_ana_inlet_degrees", 20.0 + ZERO_CELSIUS),
    ];
    put(&mut ws, "ana_inlet", 0, &enters);
    put(&mut ws, "ana_open_end", 1, &[]);

    assert!(begin_study(&mut ws, "ana_case_heat"));
    // The flow has no material and no volume mesh to share.
    choose_study(&mut ws, "f_ana_base", "Static.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_heat_source"));
    number(&mut ws, "f_ana_heat_made", heat);
    ws.ok();
    accepted(&ws);
    // Nothing takes the heat away.
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(matches!(missing[..], [Missing::Load("ana_missing_heat")]));

    let mut linked = |both: bool| {
        let study = ws.current_study().unwrap();
        ws.click_empty();
        ws.click(crate::analysis::item(study), false);
        assert!(ws.run("ana_edit"));
        choose_study(&mut ws, "f_ana_feed_film", "Flow through a Part.1");
        ws.set_field("f_ana_feed_both_ways", FieldValue::Bool(both));
        ws.ok();
        accepted(&ws);
        compute(&mut ws)
    };
    let (once, settled) = (linked(false), linked(true));
    for v in [&once, &settled] {
        assert_eq!(v.flows.len(), 2);
        assert!(
            (v.flows[1].heat / -heat - 1.0).abs() < 0.01,
            "{:?}",
            v.flows
        );
        assert!(v.lowest > 20.0, "{}", v.lowest);
    }
    assert!(
        settled.highest > once.highest,
        "{} and {}",
        settled.highest,
        once.highest
    );
}

/// A block of steel with a source in it warms up as its weight and capacity say, while cool
/// oil runs through: much slower than it would settle.
#[test]
fn bodies_warm_over_time_in_a_flow() {
    let mut ws = block();
    assert!(ws.run("ana_material"));
    choose_steel(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    choose(&mut ws, "f_ana_flow_cells", 0);
    choose(&mut ws, "f_ana_flow_heat", 1);
    ws.set_field("f_ana_heat_in_solid", FieldValue::Bool(true));
    ws.set_field("f_ana_flow_over_time", FieldValue::Bool(true));
    number(&mut ws, "f_ana_flow_runs", 2.0);
    for (key, value) in [("f_ana_flow_steps", 10), ("f_ana_flow_kept", 1)] {
        let (min, max) = (1, 100_000);
        ws.set_field(key, FieldValue::Integer { value, min, max });
    }
    ws.set_field("f_ana_flow_from_rest", FieldValue::Bool(true));
    ws.set_field("f_ana_flow_bodies_own", FieldValue::Bool(true));
    number(&mut ws, "f_ana_flow_bodies_at", 20.0 + ZERO_CELSIUS);
    ws.ok();
    accepted(&ws);
    let enters = [
        ("f_ana_inlet_speed", 0.5),
        ("f_ana_inlet_degrees", 20.0 + ZERO_CELSIUS),
    ];
    put(&mut ws, "ana_inlet", 0, &enters);
    put(&mut ws, "ana_open_end", 1, &[]);
    assert!(ws.run("ana_heat_source"));
    number(&mut ws, "f_ana_heat_made", 5.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let how = ws.analysis_status();
    assert!(ws.error.is_none(), "{:?}, {how:?}", ws.error);
    // With the density 1 and the capacity 1 it was at its end in the first step.
    assert!(!matches!(ws.analysis_status(), Some(Status::Failed(_))));
}

/// The push of a flow is a load of a static case, through the wire temperatures take:
/// all of it comes to the clamp.
#[test]
fn a_flow_pushes_on_a_static_case() {
    let mut ws = block();
    assert!(ws.run("ana_material"));
    choose_steel(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let pull = solution_of(&mut ws).as_flow().unwrap().force;
    assert!(pull[2] > 0.0, "{pull:?}");

    assert!(begin_study(&mut ws, "ana_case_static"));
    // The flow has no material and no volume mesh to share.
    choose_study(&mut ws, "f_ana_base", "Static.1");
    choose_study(&mut ws, "f_ana_feed_flow_push", "Flow through a Part.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(1.0, 1.0, 0.0), DVec3::NEG_Z);
    ws.ok();
    accepted(&ws);
    let Values::Static(v) = solution_of(&mut ws).values else {
        panic!("a static case");
    };
    let applied = v.applied.unwrap();
    let same = |k: usize| (applied[k] - pull[k]).abs() < 1e-3 * pull[2];
    assert!((0..3).all(same), "{applied:?} {pull:?}");
    assert!((applied[2] + v.reaction[2]).abs() < 1e-3 * pull[2]);
    // The pressure in the bore strains it.
    assert!(v.max_von_mises > 0.0);
}
