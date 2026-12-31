// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Flow Network finds over time in the window, and in the loads of
//! another study (docs/design/network.md, "Into other studies").

use crate::analysis::Moment;
use crate::bars::{analysis_of, Made};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::heat_tests;
use crate::network_tests::{add, cell, choose as pick, near, values, Set::*};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;

/// Air blows from point 1 to point 2 through a pipe for 100 s; at point 1 it
/// gets warmer by 3 K each second, from 293.15 K on.
fn blown(made: Made) -> Workspace {
    let mut ws = analysis_of(made);
    assert!(begin_study(&mut ws, "ana_case_network"));
    pick(&mut ws, "f_ana_net_look", 2);
    pick(&mut ws, "f_ana_net_fluid", 1);
    ws.set_field("f_ana_net_time", FieldValue::Number(100.0));
    ws.ok();
    accepted(&ws);
    let warm = [
        ("f_ana_net_point", Count(1)),
        ("f_ana_net_pressure", Number(0.102)),
        ("f_ana_net_changes", Choice(2)),
    ];
    let table = ("f_ana_net_rows_temperature", "0 293.15; 100 593.15");
    add(&mut ws, "ana_net_open_end", &warm, Some(table));
    let rows = [("f_ana_net_point", Count(2))];
    add(&mut ws, "ana_net_open_end", &rows, None);
    let pipe = [("f_ana_net_from", Count(1)), ("f_ana_net_to", Count(2))];
    add(&mut ws, "ana_net_pipe", &pipe, None);
    ws
}

/// A kilogram that gives 10 W for each kelvin to surroundings of 300 K:
/// after 50 s, its time constant, 1/e of the 100 K is left.
#[test]
fn a_metal_part_cools_down() {
    let mut ws = blown(Made::OneBody);
    let metal = [
        ("f_ana_net_mass", Number(1.0)),
        ("f_ana_net_cp", Number(500.0)),
        ("f_ana_net_temperature_start", Number(400.0)),
    ];
    add(&mut ws, "ana_net_metal", &metal, None);
    let path = [
        ("f_ana_net_with", Choice(2)),
        ("f_ana_net_path_conductance", Number(10.0)),
        ("f_ana_net_outside", Number(300.0)),
    ];
    add(&mut ws, "ana_net_heat_path", &path, None);
    let v = values(&mut ws);
    let line = &v.charts["metal"][0];
    assert_eq!(line.0, "Metal Part.1");
    let after = line.1.iter().find(|p| p[0] >= 50.0 - 1e-9).unwrap();
    let known = 300.0 + 100.0 * (-after[0] / 50.0).exp();
    near(after[1], known, 1e-3);
    near(cell(&v, "metal", "Metal Part", 3), 400.0, 1e-6);
}

/// The end of a bar is as warm as the air at half the time: 443.15 K.
#[test]
pub(crate) fn a_face_has_the_temperature_of_a_point_at_a_moment() {
    let mut ws = blown(Made::OneBody);
    values(&mut ws);
    heat_tests::case(&mut ws, "ana_case_heat", &[]);
    heat_tests::put(&mut ws, "ana_fixed_temperature", 0, &[]);
    assert!(ws.run("ana_fixed_temperature"));
    let (at, out) = heat_tests::ENDS[1];
    click_at(&mut ws, at, out);
    let has = |ws: &mut Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(has(&mut ws, "f_ana_degrees"));
    choose(
        &mut ws,
        "f_ana_course_temperature",
        "Flow Network.1: Open End.1",
    );
    assert!(!has(&mut ws, "f_ana_degrees"));
    pick(&mut ws, "f_ana_feed_when", 1);
    ws.set_field("f_ana_feed_time", FieldValue::Number(50.0));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert_eq!(study.inputs.len(), 1);
    assert_eq!(study.inputs[0].moment, Moment::At(50.0));
    let v = heat_tests::compute(&mut ws);
    assert!((v.highest - 170.0).abs() < 0.01, "{}", v.highest);
    // The load itself keeps what is typed.
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(study.inputs[0].course.is_some());
}
