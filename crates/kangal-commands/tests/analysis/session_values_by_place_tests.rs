// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sessions with loads that differ from place to place and bodies that
//! are stiffer or stressed before the loads (docs/design/values-by-place.md).

use crate::analysis::{Analysis, Load, StaticValues, StudyKind, VariesBy};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::{missing, Missing};
use crate::bars::{analysis_of, clamp, press, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::heat_tests::{case, compute, put, ENDS};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

fn analysis(ws: &Workspace) -> &Analysis {
    ws.cx.doc.analysis().unwrap()
}

fn choose(ws: &mut Workspace, key: &'static str, option: &str) {
    let fields = ws.dialog().expect("a dialog");
    let row = fields.iter().find(|f| f.key == key).map(|f| f.value);
    let Some(FieldValue::Choice { options, .. }) = row else {
        panic!("{key} is no choice: {row:?}");
    };
    let selected = options.iter().position(|o| *o == option).unwrap();
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

fn along(v: &StaticValues) -> f64 {
    v.reaction[0]
}

/// A pressure on the free end, 20 wide and 10 high, that grows from 0 to
/// 2 MPa across the width: 200 N, and twice that when it acts two times.
#[test]
fn a_pressure_follows_a_formula() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    assert!(ws.run("ana_pressure"));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    choose(&mut ws, "f_ana_varies", "ana_varies_formula");
    assert!(!has(&ws, "f_ana_pressure") && has(&ws, "f_ana_varies_times"));
    ws.set_field_text("f_ana_varies_formula", "1 MPa * y / 10");
    assert!(has(&ws, "f_ana_varies_problem"), "it is no pressure");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_pressure"));
    ws.set_field_text("f_ana_varies_formula", "1 MPa * y / 10 mm");
    assert!(!has(&ws, "f_ana_varies_problem"));
    ws.ok();
    accepted(&ws);
    let load = &analysis(&ws).studies[0].loads[0];
    assert_eq!(load.what, Load::Pressure(1.0), "it acts once");
    let id = load.id;
    let held = along(&solve(&mut ws));
    assert!((held - 200.0).abs() < 1e-3, "{held}");
    // It is opened again as it was made.
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.field_text("f_ana_varies_formula"), "1 MPa * y / 10 mm");
    ws.set_field("f_ana_varies_times", FieldValue::Number(2.0));
    ws.ok();
    accepted(&ws);
    let held = along(&solve(&mut ws));
    assert!((held - 400.0).abs() < 1e-3, "{held}");
}

/// The same from four points in a plane; then it has to come to 210 N.
#[test]
fn a_pressure_comes_from_points() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    assert!(ws.run("ana_pressure"));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    choose(&mut ws, "f_ana_varies", "ana_varies_points");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_pressure"), "it has no points");
    let rows = "120 0 0 0; 120 20 0 2; 120 20 10 2; 120 0 10 0";
    ws.set_field_text("f_ana_varies_table", rows);
    choose(&mut ws, "f_ana_varies_between", "ana_spread_linear");
    ws.ok();
    accepted(&ws);
    let load = &analysis(&ws).studies[0].loads[0];
    let by = load.varies.as_ref().map(|v| &v.by);
    assert!(matches!(by, Some(VariesBy::Points { rows, .. }) if rows.len() == 4));
    let id = load.id;
    let held = along(&solve(&mut ws));
    assert!((held - 200.0).abs() < 1e-3, "{held}");
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    ws.set_field("f_ana_varies_sums", FieldValue::Bool(true));
    // About the origin: the push lies at 40 / 3 along Y, at 5 along Z.
    for (key, v) in [
        ("f_ana_force_x", -210.0),
        ("f_ana_moment_y", -210.0 * 5.0 / 1000.0),
        ("f_ana_moment_z", 210.0 * 40.0 / 3.0 / 1000.0),
    ] {
        ws.set_field(key, FieldValue::Number(v));
    }
    ws.ok();
    accepted(&ws);
    let held = along(&solve(&mut ws));
    assert!((held - 210.0).abs() < 1e-3, "{held}");
}

/// A bar of two bodies twice as stiff gives half as much; a study that does
/// not know that says so.
#[test]
fn bodies_are_stiffer_and_stressed() {
    let mut ws = analysis_of(Made::TwoBodies);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    let plain = solve(&mut ws).max_displacement;
    assert!(ws.run("ana_bodies"));
    ws.press("f_ana_mark_all");
    choose(&mut ws, "f_ana_varies", "ana_varies_formula");
    ws.set_field_text("f_ana_varies_formula", "2");
    ws.ok();
    accepted(&ws);
    let stiff = |ws: &Workspace| {
        let bodies = &analysis(ws).bodies;
        bodies.iter().filter(|b| b.stiffer.is_some()).count()
    };
    assert_eq!(stiff(&ws), 2);
    let half = solve(&mut ws).max_displacement;
    assert!((half / plain - 0.5).abs() < 0.005, "{half} {plain}");
    assert!(ws.run("ana_bodies"));
    ws.press("f_ana_mark_all");
    ws.set_field("f_ana_locked", FieldValue::Bool(true));
    ws.set_field("f_ana_locked_1", FieldValue::Number(80.0));
    ws.ok();
    accepted(&ws);
    let a = analysis(&ws);
    assert!(a.bodies.iter().all(|b| b.locked == Some([80.0, 0.0, 0.0])));
    // In a motion over time they would be left out unseen; a nonlinear study
    // knows them.
    let mut a = a.clone();
    let mut lacks = |of: fn(&StudyKind) -> bool| {
        a.studies[0].kind = StudyKind::all_new().find(of).unwrap();
        let lacks = missing(&a, &a.studies[0], &ws.cx.analysis);
        let own = lacks.iter().filter(|m| matches!(m, Missing::OwnState(_)));
        own.count()
    };
    assert_eq!(lacks(|k| matches!(k, StudyKind::MotionOverTime(_))), 2);
    assert_eq!(lacks(|k| matches!(k, StudyKind::Nonlinear(_))), 0);
}

/// The end of the bar at `end` with a load of heat that follows a formula.
fn heated(ws: &mut Workspace, command: &str, end: usize, formula: &str, values: &[(&str, f64)]) {
    assert!(ws.run(command), "{command}");
    click_at(ws, ENDS[end].0, ENDS[end].1);
    choose(ws, "f_ana_varies", "ana_varies_formula");
    ws.set_field_text("f_ana_varies_formula", formula);
    for (key, value) in values {
        ws.set_field(key, FieldValue::Number(*value));
    }
    assert!(!has(ws, "f_ana_varies_problem"), "{formula}");
    ws.ok();
    accepted(ws);
}

/// 20 °C and up to 10 K more across both ends: nothing between is colder or
/// warmer. Then heat that grows from 0 to 2000 W/m² across one end, 20 by 10 mm:
/// 0.2 W, and three times that.
#[test]
fn heat_differs_from_place_to_place() {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let at = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
    for end in 0..2 {
        heated(
            &mut ws,
            "ana_fixed_temperature",
            end,
            "10 K * y / 20 mm",
            &at,
        );
    }
    let v = compute(&mut ws);
    assert!((v.lowest - 20.0).abs() < 1e-6, "{}", v.lowest);
    assert!((v.highest - 30.0).abs() < 1e-6, "{}", v.highest);
    for times in [1.0, 3.0] {
        let mut ws = analysis_of(Made::OneBody);
        case(&mut ws, "ana_case_heat", &[]);
        put(&mut ws, "ana_fixed_temperature", 0, &at);
        assert!(ws.run("ana_heat_flow"));
        click_at(&mut ws, ENDS[1].0, ENDS[1].1);
        assert!(!has(&ws, "f_ana_varies"), "as one heat it has no places");
        choose(&mut ws, "f_ana_heat_as", "ana_as_flux");
        choose(&mut ws, "f_ana_varies", "ana_varies_formula");
        ws.set_field_text("f_ana_varies_formula", "1000 W/m2 * y / 10 mm");
        assert!(!has(&ws, "f_ana_heat_flux") && has(&ws, "f_ana_varies_times"));
        ws.set_field("f_ana_varies_times", FieldValue::Number(times));
        ws.ok();
        accepted(&ws);
        // The static case the analysis began with stands before it.
        let study = ws.current_study().unwrap();
        let load = &analysis(&ws).study(study).unwrap().loads[1];
        assert_eq!(load.what, Load::HeatFlux(times));
        let v = compute(&mut ws);
        assert!((v.quality.into - 0.2 * times).abs() < 1e-6, "{times}");
    }
}

/// A film from points that all have the same value is an even one.
#[test]
fn a_film_from_points() {
    let film = |by_place: bool| {
        let mut ws = analysis_of(Made::OneBody);
        case(&mut ws, "ana_case_heat", &[]);
        let hot = [("f_ana_degrees", 100.0 + ZERO_CELSIUS)];
        put(&mut ws, "ana_fixed_temperature", 0, &hot);
        assert!(ws.run("ana_convection"));
        click_at(&mut ws, ENDS[1].0, ENDS[1].1);
        match by_place {
            true => {
                choose(&mut ws, "f_ana_varies", "ana_varies_points");
                let rows = "120 0 0 250; 120 20 0 250; 120 20 10 250; 120 0 10 250";
                ws.set_field_text("f_ana_varies_table", rows);
                ws.set_field("f_ana_varies_times", FieldValue::Number(2.0));
            }
            false => ws.set_field("f_ana_film", FieldValue::Number(500.0)),
        }
        ws.ok();
        accepted(&ws);
        compute(&mut ws).flows[1].heat
    };
    let (even, from_points) = (film(false), film(true));
    assert!(
        (from_points / even - 1.0).abs() < 1e-6,
        "{from_points} {even}"
    );
}

/// The bar as a scan with two cubes of 4 left empty in it, as a file.
fn scan_stl() -> Vec<u8> {
    let skin = crate::test_support::cube();
    let boxes = [
        ([0.0; 3], [LENGTH, 20.0, 10.0], false),
        ([28.0, 8.0, 3.0], [4.0; 3], true),
        ([88.0, 8.0, 3.0], [4.0; 3], true),
    ];
    let low = skin.vertices.iter().copied().reduce(DVec3::min).unwrap();
    let high = skin.vertices.iter().copied().reduce(DVec3::max).unwrap();
    let mut text = String::from("solid scan\n");
    for (from, size, turned) in boxes {
        for t in &skin.triangles {
            let [a, b, c] = *t;
            let corners = if turned { [a, c, b] } else { [a, b, c] };
            text += "facet normal 0 0 0\nouter loop\n";
            for k in corners {
                let p = (skin.vertices[k as usize] - low) / (high - low);
                let p = DVec3::from(from) + p * DVec3::from(size);
                text += &format!("vertex {} {} {}\n", p.x, p.y, p.z);
            }
            text += "endloop\nendfacet\n";
        }
    }
    (text + "endsolid scan\n").into_bytes()
}

/// 128 mm3 of holes in 24000: they are found, kept with the analysis, and the bar
/// gets a little longer and lighter.
#[test]
fn a_scan_shows_the_holes_of_a_body() {
    let mut ws = crate::bars::part(1);
    assert!(ws.import_file("scan.stl", &scan_stl()));
    ws.ok();
    crate::bars::analyse(&mut ws);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    let plain = solve(&mut ws).max_displacement;
    assert!(ws.run("ana_bodies"));
    if ws.dialog().unwrap().iter().all(|f| f.key != "f_ana_flaws") {
        ws.press("f_ana_mark_all");
    }
    ws.set_field("f_ana_flaws", FieldValue::Bool(true));
    assert_eq!(ws.list_rows("f_ana_flaws_scan").len(), 1);
    ws.set_field("f_ana_flaws_voxel", FieldValue::Length(0.5));
    ws.press("f_ana_flaws_find");
    ws.ok();
    accepted(&ws);
    let own = analysis(&ws).bodies.iter().find_map(|b| b.flaws.clone());
    let own = own.expect("the holes");
    assert_eq!(own.holes.len(), 2);
    assert!((own.volume() - 128.0).abs() < 1e-6, "{}", own.volume());
    let longer = solve(&mut ws).max_displacement / plain;
    // Its section is 0.5 % smaller on the average, and round a hole softer still.
    assert!(longer > 1.005 && longer < 1.04, "{longer}");
}
