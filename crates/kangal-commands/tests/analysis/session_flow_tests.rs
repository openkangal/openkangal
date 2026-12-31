// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow through a Part and Flow around a Part (docs/design/flow-case.md) in
//! the window: a block of 20 by 20 by 60 with a bore of 10, oil through the
//! bore and air around the block.

use crate::analysis::{
    FlowBegins, FlowLayers, FlowModel, FlowOnset, FlowValues, GasLaw, Load, Medium, SunBy, Toward,
    SHINING_WALL,
};
use crate::analysis_state::Status;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::plates::{field, is_cylinder, pad_of};
use crate::common::products::{pad, rectangle};
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::naming::SubRef;
use crate::results_tests::cells;
use crate::static_case_tests::{accepted, tree_row};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Face;
use std::f64::consts::PI;

const LENGTH: f64 = 60.0;
/// The two ends of the bore: a place on the flat face, and its normal.
const ENDS: [(DVec3, DVec3); 2] = [
    (DVec3::new(1.0, 1.0, 0.0), DVec3::NEG_Z),
    (DVec3::new(1.0, 1.0, LENGTH), DVec3::Z),
];

pub(super) fn block() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let bore = Some((DVec2::new(10.0, 10.0), 5.0));
    pad_of(&mut ws, 20.0, 20.0, LENGTH, bore);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    ws
}

pub(super) fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let FieldValue::Choice { options, .. } = field(ws, key) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

pub(super) fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Oil that is thick enough for a flow without swirls.
pub(super) fn oil(ws: &mut Workspace) {
    choose(ws, "f_ana_medium", Medium::KEYS.len() - 1);
    number(ws, "f_ana_fluid_density", 870.0);
    number(ws, "f_ana_fluid_viscosity", 50.0);
}

/// A flow through a part begins with water; only gases have these questions.
fn air(ws: &mut Workspace) {
    choose(ws, "f_ana_medium", Medium::Air.index());
}

/// A click on the wall of the bore.
fn click_bore(ws: &mut Workspace) {
    let shape = &ws.cx.build.shapes[0];
    let is_round = |f: &Face| is_cylinder(&f.surface);
    let bore = shape.solid.faces.iter().position(is_round).unwrap();
    let body = shape.feature;
    ws.click_sub(body, SubRef::Face(bore), false);
}

/// A click on the end `n` with `command`, and its values.
pub(super) fn put(ws: &mut Workspace, command: &str, n: usize, values: &[(&'static str, f64)]) {
    assert!(ws.run(command), "{command}");
    click_at(ws, ENDS[n].0, ENDS[n].1);
    for (key, v) in values {
        number(ws, key, *v);
    }
    ws.ok();
    accepted(ws);
}

/// Compute and Results; they stay open.
pub(super) fn computed(ws: &mut Workspace) -> FlowValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    let why: Vec<&String> = ws.cx.analysis.failed.values().map(|f| &f.1).collect();
    assert_eq!(ws.error, None, "{why:?}");
    // A study nothing was picked for has the study map in front, which shows what came
    // out on its card; else Compute opens Results by itself.
    if ws.shows_study_map() {
        assert_eq!(ws.active_id(), None);
        assert!(ws.run("ana_results"));
    }
    assert_eq!(ws.active_id(), Some("ana_results"));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let study = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(study).unwrap().solution.as_ref().unwrap();
    solution.as_flow().unwrap().clone()
}

#[test]
fn oil_runs_through_a_bore() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    // Nothing lets it in yet; a material of the block is not asked for.
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert_eq!(missing.len(), 1, "{missing:?}");
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let v = computed(&mut ws);
    let through = 1.0 * PI / 4.0 * 0.01_f64.powi(2);
    assert!((v.rate() / through - 1.0).abs() < 0.02, "{}", v.rate());
    // More than in a long pipe, for the profile is still forming.
    let long = 32.0 * 0.05 * 1.0 * (LENGTH / 1e3) / 0.01_f64.powi(2);
    let loss = v.loss().unwrap();
    assert!(loss > long && loss < 2.0 * long, "{loss} for {long}");
    assert!(!v.turbulent && v.quality.mass < 1e-3);
    // The picture is the fluid in a cut through the bore.
    assert!(ws.preview.is_some());
    assert_eq!(ws.list_rows("f_ana_flow_ends").len(), 2);
    assert!(ws.field_text("f_ana_flow_loss").ends_with("Pa"));
    // Speed, pressure, friction; no gas is pressed together, no substance carried.
    for shown in [
        "ana_show_speed",
        "ana_show_flow_pressure",
        "ana_show_wall_shear",
    ] {
        let FieldValue::Choice { options, .. } = field(&ws, "f_ana_show") else {
            panic!("what is shown is no choice");
        };
        let selected = options.iter().position(|o| *o == shown).unwrap();
        choose(&mut ws, "f_ana_show", selected);
        assert!(ws.preview.is_some(), "{shown}");
    }
    choose(&mut ws, "f_ana_arrows", 1);
    ws.set_field(
        "f_ana_flow_lines",
        FieldValue::Integer {
            value: 12,
            min: 0,
            max: 200,
        },
    );
    assert!(ws.preview.is_some());
    ws.ok();
    accepted(&ws);
}

/// The mesh all studies share says where the cells of a flow are smaller: its size on the bore
/// makes more of them, and what was computed before is no longer up to date.
#[test]
fn a_size_of_the_mesh_is_that_of_the_flow_too() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    choose(&mut ws, "f_ana_flow_cells", 0);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let count = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        let study = a.study(ws.current_study().unwrap()).unwrap();
        study.solution.as_ref().unwrap().elements
    };
    let usual = computed(&mut ws);
    let coarse = count(&ws);
    ws.ok();
    assert!(ws.run("ana_local_size"));
    click_bore(&mut ws);
    ws.set_field("f_ana_local_size", FieldValue::Length(0.6));
    ws.ok();
    accepted(&ws);
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    let finer = computed(&mut ws);
    assert!(count(&ws) > 3 * coarse / 2, "{} from {coarse}", count(&ws));
    let loss = [&usual, &finer].map(|v| v.loss().unwrap());
    assert!((loss[1] / loss[0] - 1.0).abs() < 0.1, "{loss:?}");
}

/// The dialog of an inlet: the same number means something else as soon as
/// it is given in another way, and comes back when it is opened again.
#[test]
fn an_inlet_is_given_as_a_volume() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_inlet"));
    click_at(&mut ws, ENDS[0].0, ENDS[0].1);
    choose(&mut ws, "f_ana_inlet_as", 1);
    number(&mut ws, "f_ana_inlet_volume", 12.0);
    ws.ok();
    accepted(&ws);
    let study = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let Load::Inlet { amount, .. } = a.study(study).unwrap().loads[0].what else {
        panic!("no inlet");
    };
    assert_eq!((amount.index(), amount.value()), (1, 12.0));
    let row = tree_row(&ws, "Inlet.1");
    ws.click(row.item.unwrap(), false);
    assert!(ws.run("ana_edit"));
    let shown = field(&ws, "f_ana_inlet_volume");
    assert_eq!(shown, FieldValue::Number(12.0));
    ws.cancel();
}

/// Creeping flow: the force grows with the speed, and points along it.
#[test]
fn a_stream_pushes_on_a_block() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_around"));
    oil(&mut ws);
    number(&mut ws, "f_ana_stream_speed", 0.1);
    choose(&mut ws, "f_ana_toward", Toward::X.index());
    choose(&mut ws, "f_ana_flow_cells", 0);
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    let [x, y, z] = v.force;
    assert!(x > 0.0 && y.abs() < 0.05 * x && z.abs() < 0.05 * x);
    let s = v.stream.unwrap();
    // The block hides 20 by 60 of the stream.
    let area = 0.020 * 0.060;
    let hand = x / (0.5 * 870.0 * 0.1_f64.powi(2) * area);
    assert!((s.drag / hand - 1.0).abs() < 0.02, "{} for {hand}", s.drag);
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// A bore with a second body across it, ten thick from the lower end and wide enough to
/// reach into the wall, and a flow of oil through it.
fn bore_with_a_body() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let bore = Some((DVec2::new(10.0, 10.0), 5.0));
    pad_of(&mut ws, 20.0, 20.0, LENGTH, bore);
    ws.click_empty();
    assert!(ws.run("insert_body"));
    let corners = [DVec2::new(4.0, 4.0), DVec2::new(16.0, 16.0)];
    pad(&mut ws, false, rectangle(corners[0], corners[1]), 10.0);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    ws
}

/// A body across the bore as a filter: it is no wall, and takes the pressure its
/// data sheet says.
#[test]
fn a_body_is_a_filter() {
    let mut ws = bore_with_a_body();
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 0.2)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    assert!(ws.run("ana_flow_zone"));
    click_at(&mut ws, DVec3::new(4.0, 10.0, 5.0), DVec3::NEG_X);
    number(&mut ws, "f_ana_zone_linear", 5e5);
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    ws.cancel();
    // 5e5 Pa/m at 1 m/s over 10 mm at 0.2 m/s; the bore itself takes 192 Pa.
    let loss = v.loss().unwrap();
    assert!(loss > 1100.0 && loss < 1300.0, "{loss}");
}

/// The same body as a fan with a curve, between two open ends: the flow finds the point
/// where the fan and the bore agree.
#[test]
fn a_body_is_a_fan_by_its_curve() {
    let mut ws = bore_with_a_body();
    put(&mut ws, "ana_open_end", 0, &[]);
    put(&mut ws, "ana_open_end", 1, &[]);
    assert!(ws.run("ana_flow_zone"));
    click_at(&mut ws, DVec3::new(4.0, 10.0, 5.0), DVec3::NEG_X);
    choose(&mut ws, "f_ana_zone_does", 7);
    choose(&mut ws, "f_ana_zone_toward", 2);
    number(&mut ws, "f_ana_zone_rise", 1000.0);
    number(&mut ws, "f_ana_zone_most", 6.0);
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    ws.cancel();
    // Of 6 l/min: friction in the bore alone, 1222 Pa at all of it, leaves 0.562. The oil
    // also comes from rest and shapes its profile, some 1410 Pa at all of it: 0.44.
    let part = v.rate().abs() / 1e-4;
    assert!(part > 0.35 && part < 0.55, "{part}");
}

/// The switches of a flow bring their rows, and take them away.
#[test]
fn a_flow_is_asked_for_more() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    // Gases mix into air only.
    assert!(!has(&ws, "f_ana_air_mixes"));
    air(&mut ws);
    for (switch, row) in [
        ("f_ana_flow_over_time", "f_ana_flow_steps"),
        ("f_ana_flow_carries", "f_ana_flow_spreads"),
        ("f_ana_grains", "f_ana_grain_eddies"),
        ("f_ana_air_mixes", "f_ana_air_weighs"),
    ] {
        assert!(!has(&ws, row));
        ws.set_field(switch, FieldValue::Bool(true));
        assert!(has(&ws, row), "{row}");
        ws.set_field(switch, FieldValue::Bool(false));
        assert!(!has(&ws, row));
    }
    ws.cancel();
}

/// A burner of the simplest kind: mixed gas burns in the bore. The switch takes away
/// what does not go with it.
#[test]
fn gas_burns_in_a_bore() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(has(&ws, "f_ana_flow_carries") && !has(&ws, "f_ana_flame_fuel"));
    ws.set_field("f_ana_fire", FieldValue::Bool(true));
    assert!(has(&ws, "f_ana_flame_fuel") && has(&ws, "f_ana_fire_shine"));
    assert!(!has(&ws, "f_ana_flow_carries") && !has(&ws, "f_ana_fluid_fast"));
    ws.ok();
    accepted(&ws);
    let enters = [("f_ana_inlet_speed", 1.0), ("f_ana_inlet_share", 0.04)];
    put(&mut ws, "ana_inlet", 0, &enters);
    put(&mut ws, "ana_open_end", 1, &[]);
    let v = computed(&mut ws);
    let fire = v.fire.unwrap();
    // 78.5 mm² at 1 m/s, some 1.18 kg/m³, 4 % of it with 50 MJ/kg.
    assert!((fire.fed / 185.0 - 1.0).abs() < 0.05, "{fire:?}");
    assert!(fire.power > 0.98 * fire.fed && fire.hottest > 1300.0);
    assert!(ws.field_text("f_ana_fire_power").contains('/'));
    assert!(ws.field_text("f_ana_fire_left").ends_with("ppm"));
    ws.ok();
    accepted(&ws);
}

/// Moist, stale air through the bore: how old it gets, how people would feel in it, and that
/// a load for its gases needs an inlet at the same faces.
#[test]
fn the_air_of_a_room_is_judged() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!has(&ws, "f_ana_air_people"));
    air(&mut ws);
    choose(&mut ws, "f_ana_flow_heat", 1);
    for key in ["f_ana_air_mixes", "f_ana_air_age_asked", "f_ana_air_people"] {
        ws.set_field(key, FieldValue::Bool(true));
    }
    // Carbon dioxide beside the vapour, which says the humidity itself.
    choose(&mut ws, "f_ana_air_gas_2", 2);
    ws.set_field("f_ana_air_weighs", FieldValue::Bool(false));
    assert!(has(&ws, "f_ana_air_clo") && !has(&ws, "f_ana_air_humidity"));
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 0.3)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let brings = [("f_ana_gases_humidity", 50.0), ("f_ana_gases_second", 0.1)];
    put(&mut ws, "ana_gases_in", 0, &brings);
    let v = computed(&mut ws);
    let [vapour, dioxide, none] = v.ends[1].gases.unwrap();
    // Half of 2337 Pa at 20 °C is 7.2 g of water in a kilogram.
    assert!((vapour - 0.0072).abs() < 2e-4, "{vapour}");
    assert!((dioxide - 0.001).abs() < 1e-5 && none == 0.0, "{dioxide}");
    let air = v.air.unwrap();
    assert!((air.wettest.unwrap() - 0.5).abs() < 0.01 && air.dew == Some(0.0));
    // 60 mm at 0.3 m/s in the mean; the middle goes through twice as fast.
    let age = air.age.unwrap();
    assert!(age.mean > 0.08 && age.mean < 0.5, "{age:?}");
    assert!((age.changes_in - 2.0 * age.mean).abs() < 1e-12);
    assert!(ws.field_text("f_ana_air_age").contains('/'));
    ws.cancel();
}

/// The wall of the bore lets in half as much again as its end does.
#[test]
fn a_wall_of_a_bore_blows() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    assert!(ws.run("ana_blowing_wall"));
    let through = 870.0 * PI / 4.0 * 0.01_f64.powi(2);
    number(&mut ws, "f_ana_inlet_mass", 0.5 * through);
    click_bore(&mut ws);
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    let leaves = -v.ends[1].mass;
    assert!((leaves / through / 1.5 - 1.0).abs() < 0.03, "{leaves}");
}

/// Dust in oil: it differs in size and the bore throws it back, so none is caught.
#[test]
fn a_bore_throws_grains_back() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.set_field("f_ana_grains", FieldValue::Bool(true));
    ws.set_field("f_ana_grain_differ", FieldValue::Bool(true));
    number(&mut ws, "f_ana_grain_evenness", 2.0);
    ws.set_field("f_ana_grain_sinks", FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    assert!(ws.run("ana_grain_wall"));
    number(&mut ws, "f_ana_grain_square", 1.0);
    click_bore(&mut ws);
    ws.ok();
    accepted(&ws);
    let grains = computed(&mut ws).grains.unwrap();
    assert!(grains.caught == 0.0 && grains.left > 0.5, "{grains:?}");
    assert!(grains.bounces.is_some());
    assert_eq!(
        ws.list_rows("f_ana_flow_by_size").len(),
        grains.by_size.len()
    );
    assert!(!grains.by_size.is_empty());
}

/// A second flow takes the first one to begin from, and one goes on from its own last result.
#[test]
fn a_flow_begins_from_another_one() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let first = computed(&mut ws).ends[0].pressure;
    ws.ok();
    accepted(&ws);

    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find(|s| s.kind.flowing().is_some());
    let mut again = own.unwrap().kind;
    let flow = again.flowing_mut().unwrap();
    (flow.begins, flow.rounds) = (FlowBegins::Last, 1000);
    let id = own.unwrap().id;
    ws.cx
        .doc
        .analysis_mut()
        .unwrap()
        .study_mut(id)
        .unwrap()
        .kind = again;
    let v = computed(&mut ws);
    assert!((v.ends[0].pressure / first - 1.0).abs() < 1e-2);
    ws.ok();
    accepted(&ws);
    // Another flow can be told to begin from it.
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    let keys: Vec<&str> = ws.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"f_ana_feed_begun") && keys.contains(&"f_ana_flow_begins"));
    ws.cancel();
}

/// Which equations tell of the turbulence is chosen in the study, their factors only with
/// those that have any.
#[test]
fn a_flow_says_how_its_turbulence_is_told() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(shown(&ws, "f_ana_flow_model") && !shown(&ws, "f_ana_flow_tune_leaves"));
    choose(&mut ws, "f_ana_flow_model", 2);
    ws.set_field("f_ana_flow_tune_leaves", FieldValue::Number(1.2));
    ws.set_field("f_ana_flow_bends", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find_map(|s| s.kind.flowing()).unwrap();
    let FlowModel::Tunable(t) = own.eddies.model else {
        panic!("{:?}", own.eddies)
    };
    assert_eq!((t.leaves, own.eddies.bends), (1.2, true));
}

/// Large eddies are followed over time only.
#[test]
fn a_flow_follows_its_large_eddies() {
    let mut ws = block();
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    ws.set_field("f_ana_flow_over_time", FieldValue::Bool(true));
    choose(&mut ws, "f_ana_flow_model", 4);
    assert!(shown(&ws, "f_ana_flow_eddies_small") && !shown(&ws, "f_ana_flow_bends"));
    number(&mut ws, "f_ana_flow_eddies_small", 0.5);
    // Steps that are found do not go with it.
    choose(&mut ws, "f_ana_flow_pace", 2);
    assert!(!shown(&ws, "f_ana_flow_eddies_small"));
    choose(&mut ws, "f_ana_flow_pace", 0);
    assert!(shown(&ws, "f_ana_flow_eddies_small"));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find_map(|s| s.kind.flowing()).unwrap();
    let FlowModel::Followed(f) = own.eddies_used().model else {
        panic!("{:?}", own.eddies)
    };
    assert_eq!(f.small, 0.5);
}

/// The law of a gas and its quiet ends are asked where they count.
#[test]
fn a_gas_says_its_law() {
    let mut ws = block();
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    air(&mut ws);
    assert!(!shown(&ws, "f_ana_gas_law"));
    ws.set_field("f_ana_fluid_fast", FieldValue::Bool(true));
    assert!(shown(&ws, "f_ana_gas_law") && !shown(&ws, "f_ana_gas_critical_bar"));
    choose(&mut ws, "f_ana_gas_law", 1);
    number(&mut ws, "f_ana_gas_critical_bar", 38.0);
    assert!(!shown(&ws, "f_ana_gas_quiet"));
    ws.set_field("f_ana_flow_over_time", FieldValue::Bool(true));
    // Its steps are all alike.
    assert!(!shown(&ws, "f_ana_flow_pace"));
    ws.set_field("f_ana_gas_quiet", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find_map(|s| s.kind.flowing()).unwrap();
    let GasLaw::Dense(c) = own.gas.law else {
        panic!("{:?}", own.gas)
    };
    assert!((c.pressure - 38e5).abs() < 1.0);
    assert_eq!(own.gas.quiet, Some(0.25));
}

/// Where layers turn is asked of bodies in a stream only, and its numbers with it.
#[test]
fn a_stream_says_where_its_layers_turn() {
    let mut ws = block();
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    assert!(!shown(&ws, "f_ana_flow_onset"));
    ws.cancel();
    assert!(begin_study(&mut ws, "ana_case_flow_around"));
    assert!(shown(&ws, "f_ana_flow_onset") && !shown(&ws, "f_ana_flow_stir"));
    choose(&mut ws, "f_ana_flow_onset", 2);
    number(&mut ws, "f_ana_flow_stir", 3.0);
    // The quick equation knows nothing of it.
    choose(&mut ws, "f_ana_flow_model", 1);
    assert!(!shown(&ws, "f_ana_flow_stir"));
    choose(&mut ws, "f_ana_flow_model", 0);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find_map(|s| s.kind.flowing()).unwrap();
    let FlowOnset::Found(stir) = own.eddies.onset else {
        panic!("{:?}", own.eddies)
    };
    assert_eq!(stir.percent, 3.0);
}

/// Over time with steps that are found: the course is read, and the pictures of the whole course
/// stand before those of its moments.
#[test]
fn a_flow_over_time_is_read() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.set_field("f_ana_flow_over_time", FieldValue::Bool(true));
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    // Nobody hears a flow within a part.
    assert!(shown(&ws, "f_ana_flow_pace") && !shown(&ws, "f_ana_flow_heard"));
    choose(&mut ws, "f_ana_flow_pace", 1);
    ws.set_field("f_ana_flow_runs", FieldValue::Number(0.2));
    let (value, min, max) = (4, 1, 60);
    ws.set_field("f_ana_flow_kept", FieldValue::Integer { value, min, max });
    ws.set_field("f_ana_flow_from_rest", FieldValue::Bool(true));
    ws.set_field("f_ana_flow_tone_own", FieldValue::Bool(true));
    ws.set_field("f_ana_flow_tone_at", FieldValue::Number(50.0));
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 0.2)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let course = computed(&mut ws).course.unwrap();
    assert_eq!(course.averages.len(), 3);
    assert_eq!(course.moments.len(), 4);
    assert!((course.moments[3] - 0.2).abs() < 1e-9 && course.from == Some(0.1));
    assert!(course.steps.unwrap().taken > 4);
    assert_eq!(cells(&ws, "f_ana_flow_moments").len(), 7);
    assert!(ws.field_text("f_ana_flow_steps_found").contains('/'));
    ws.ok();
    accepted(&ws);
}

/// The bore on a slice, with cells that follow the oil: as much passes as in space.
#[test]
fn a_flow_is_computed_on_a_round_section() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    choose(&mut ws, "f_ana_flow_section", 2);
    // The bore goes along z.
    choose(&mut ws, "f_ana_flow_section_axis", 2);
    ws.set_field("f_ana_flow_section_x", FieldValue::Length(10.0));
    ws.set_field("f_ana_flow_section_y", FieldValue::Length(10.0));
    ws.set_field("f_ana_flow_refine", FieldValue::Bool(true));
    let (value, min, max) = (1, 1, 8);
    let once = FieldValue::Integer { value, min, max };
    ws.set_field("f_ana_flow_refine_rounds", once);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 0.2)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let v = computed(&mut ws);
    let whole = 0.2 * PI * 25e-6;
    assert!(
        (v.ends[0].volume / whole - 1.0).abs() < 0.01,
        "{:?}",
        v.ends
    );
    ws.ok();
    accepted(&ws);
}

/// The thin layers of the mesh stand on the walls of a flow, or the study puts its own on all.
#[test]
fn a_flow_has_thin_layers_on_its_walls() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    choose(&mut ws, "f_ana_flow_layers", 1);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find_map(|s| s.kind.flowing()).unwrap();
    assert_eq!(own.layers, FlowLayers::Film);
    // By the mesh again, whose layers are on the wall of the bore.
    let id = (a.studies.iter())
        .find(|s| s.kind.flowing().is_some())
        .unwrap()
        .id;
    let a = ws.cx.doc.analysis_mut().unwrap();
    let kind = &mut a.study_mut(id).unwrap().kind;
    kind.flowing_mut().unwrap().layers = FlowLayers::Mesh;
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 0.2)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let plain = computed(&mut ws).loss().unwrap();
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_layers"));
    click_bore(&mut ws);
    ws.set_field("f_ana_layer_first", FieldValue::Length(0.1));
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    let layered = v.loss().unwrap();
    assert!((layered / plain - 1.0).abs() < 0.03, "{layered} {plain}");
    ws.ok();
    accepted(&ws);
}

/// Walls that shine, and the sun, are asked for only beside heat and where they count.
#[test]
fn a_flow_says_how_its_walls_shine() {
    let mut ws = block();
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    assert!(!shown(&ws, "f_ana_shine"));
    choose(&mut ws, "f_ana_flow_heat", 1);
    assert!(shown(&ws, "f_ana_shine") && !shown(&ws, "f_ana_shine_gives"));
    ws.set_field("f_ana_shine", FieldValue::Bool(true));
    number(&mut ws, "f_ana_shine_gives", 0.8);
    assert!(!shown(&ws, "f_ana_down"));
    choose(&mut ws, "f_ana_sun", 2);
    // Which way is down says where the sun stands.
    assert!(shown(&ws, "f_ana_down") && shown(&ws, "f_ana_sun_latitude"));
    number(&mut ws, "f_ana_sun_latitude", 41.0);
    // Smoke hides it.
    number(&mut ws, "f_ana_shine_swallows", 2.0);
    assert!(!shown(&ws, "f_ana_sun"));
    number(&mut ws, "f_ana_shine_swallows", 0.0);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let own = a.studies.iter().find_map(|s| s.kind.flowing()).unwrap();
    let shine = own.shining().unwrap();
    assert_eq!(shine.walls, 0.8);
    let Some(SunBy::Place(p)) = shine.sunlight().map(|s| s.by) else {
        panic!("{shine:?}")
    };
    assert_eq!(p.latitude, 41.0);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(
        &mut ws,
        "ana_shining_wall",
        1,
        &[("f_ana_shine_gives", 0.1)],
    );
    let a = ws.cx.doc.analysis().unwrap();
    let is_ours = |l: &Load| l.is_form(SHINING_WALL.id);
    let mut loads = a.studies.iter().flat_map(|s| &s.loads);
    assert!(loads.any(|l| is_ours(&l.what)));
}
