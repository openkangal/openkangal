// SPDX-License-Identifier: AGPL-3.0-or-later
//! Force and moment through cuts (docs/design/analysis-cut-forces.md), as a
//! user works: a steel cantilever of 120 by 20 by 10 with 100 N down at its
//! end. The shear is the same all along, the bending is force times distance,
//! and both agree with the clamp.

use super::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use super::results_tests::{cells, number, report, set_choice};
use super::static_case_tests::{accepted, solve, tree_row};
use crate::analysis::KeptResult;
use crate::command::FieldValue;
use crate::workspace::Workspace;

const FORCE: f64 = 100.0;

fn along_the_bar(ws: &mut Workspace) {
    assert!(ws.run("ana_path"));
    set_choice(ws, "f_ana_path_read", "ana_read_cuts");
    let ends = [
        ("f_ana_from_x", 10.0),
        ("f_ana_from_y", 10.0),
        ("f_ana_from_z", 5.0),
        ("f_ana_end_x", 110.0),
        ("f_ana_end_y", 10.0),
        ("f_ana_end_z", 5.0),
    ];
    for (key, v) in ends {
        ws.set_field(key, FieldValue::Length(v));
    }
    let (value, min, max) = (11, 1, 200);
    ws.set_field("f_ana_cut_count", FieldValue::Integer { value, min, max });
}

/// Distance, pull, shear 1 and 2, torque, bending 1 and 2, off by force and
/// by moment, area.
fn rows(ws: &Workspace) -> Vec<Vec<f64>> {
    let all = cells(ws, "f_ana_cut_table");
    all.iter()
        .map(|r| r[..10].iter().map(|c| number(c)).collect())
        .collect()
}

fn agrees_with_beam_theory(ws: &Workspace) {
    let all = rows(ws);
    assert_eq!(all.len(), 11);
    for r in &all {
        let bending = FORCE * (LENGTH - 10.0 - r[0]) / 1000.0;
        assert!((r[3] + FORCE).abs() < 2e-3 * FORCE, "shear {r:?}");
        assert!(
            (r[5] - bending).abs() < 2e-3 * FORCE * LENGTH / 1000.0,
            "{r:?}"
        );
        // The forces at the nodes balance: nothing pulls, whatever the mesh.
        assert!(r[1].abs() < 2e-3 * FORCE, "pull {r:?}");
        assert!(r[2].abs() < 2e-3 * FORCE, "shear {r:?}");
        assert!(r[7] < 2e-3 * FORCE, "off {r:?}");
        assert!((r[9] - 200.0).abs() < 0.1, "area {r:?}");
    }
}

#[test]
fn a_cantilever_has_an_even_shear_and_a_bending_that_grows_with_the_distance() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    solve(&mut ws);
    along_the_bar(&mut ws);
    agrees_with_beam_theory(&ws);
    assert_eq!(ws.chart("f_ana_cut_forces").series.len(), 3);
    assert_eq!(ws.chart("f_ana_cut_moments").series[1].points.len(), 11);
    assert!(ws.field_text("f_ana_cut_off").contains("restraints"));
    let directions = ws.field_text("f_ana_cut_directions");
    assert!(directions.starts_with("1 is (0, 1, 0)"), "{directions}");
    // About the clamped end the moment of the shear is the same all along.
    set_choice(&mut ws, "f_ana_cut_about", "ana_cut_about_point");
    ws.set_field("f_ana_cut_about_z", FieldValue::Length(5.0));
    ws.set_field("f_ana_cut_about_y", FieldValue::Length(10.0));
    for r in rows(&ws) {
        assert!((r[5] - FORCE * LENGTH / 1000.0).abs() < 0.03, "{r:?}");
    }
    set_choice(&mut ws, "f_ana_cut_axes", "ana_cut_axes_part");
    ws.ok();
    accepted(&ws);

    // It is kept, opens again and stands in the report and in the file.
    let a = ws.cx.doc.analysis().unwrap();
    let KeptResult::Path(kept) = &a.studies[0].kept[0].what else {
        panic!("a path");
    };
    let cuts = kept.cuts.as_ref().unwrap();
    assert!(cuts.part_axes && kept.count == 11);
    assert_eq!(cuts.about, Some([0.0, 10.0, 5.0]));
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
    let page = report(&mut ws);
    assert!(page.contains("Path.1") && page.contains("Moment Y"));
    let row = tree_row(&ws, "Path.1").item.unwrap();
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(rows(&ws).len(), 11);
    ws.cancel();

    // The plane that cuts the picture open tells its own.
    assert!(ws.run("ana_results"));
    set_choice(&mut ws, "f_ana_cut", "ana_cut_x");
    ws.set_field("f_ana_cut_at", FieldValue::Length(60.0));
    let through = cells(&ws, "f_ana_cut_through");
    let bending = number(&through[0][5]);
    assert!((bending - 6.0).abs() < 0.02, "{through:?}");
    ws.cancel();
}

/// Under its own weight alone the shear is what hangs in front of the cut,
/// also between the nodes. 9.81 m/s² on 7850 kg/m³ and 200 mm² are 0.0154 N
/// for each mm.
#[test]
fn a_bar_under_its_weight_carries_what_hangs_in_front_of_each_cut() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    assert!(ws.run("ana_acceleration"));
    ws.press("f_ana_weight");
    ws.ok();
    accepted(&ws);
    let v = solve(&mut ws);
    // The load itself first: volume, density and gravity, down.
    let density = crate::material::builtin("Steel").unwrap().density;
    let weight = density * 9.80665 * LENGTH * 200.0 * 1e-9;
    let applied = v.applied.unwrap();
    assert!(
        (applied[2] / -weight - 1.0).abs() < 1e-6,
        "{applied:?} for {weight}"
    );
    along_the_bar(&mut ws);
    let all = cells(&ws, "f_ana_cut_table");
    // Without a face under the load nothing is held against the clamp.
    let shear: Vec<f64> = all.iter().map(|r| number(&r[3])).collect();
    let end = shear[0] / (LENGTH - 10.0);
    let said = ws.field_text("f_ana_cut_stress");
    assert!(end < 0.0, "{all:?} {said}, held {:?}", v.reaction);
    for (i, v) in shear.iter().enumerate() {
        let wanted = end * (LENGTH - 10.0 - 10.0 * i as f64);
        assert!((v - wanted).abs() < 5e-3 * shear[0].abs(), "{i}: {shear:?}");
    }
    ws.cancel();
}

/// Two bodies stuck to each other: a cut through one of them, and none
/// through one that is left out.
#[test]
fn bodies_can_be_left_out_of_the_cuts() {
    let mut ws = analysis_of(Made::TwoBodies);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    solve(&mut ws);
    along_the_bar(&mut ws);
    let whole = cells(&ws, "f_ana_cut_table");
    assert_eq!(ws.list_rows("f_ana_cut_bodies").len(), 2);
    let click = FieldValue::List {
        rows: 2,
        selected: Some(1),
    };
    ws.set_field("f_ana_cut_bodies", click);
    let first = cells(&ws, "f_ana_cut_table");
    assert_eq!(first[1][5], whole[1][5], "x = 20 is in the first body");
    assert_eq!(first[9][5], "-", "x = 100 is in the one left out");
    // One body carries only its share: nothing is held against the clamp.
    assert!(first[0].len() < whole[0].len());
    ws.cancel();
}
