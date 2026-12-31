// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame study in the window (docs/design/frame-case.md): a steel bar of 120 by
//! 20 by 10, in one piece and of two bodies, held at one end.

use crate::analysis::{FormCell, Values};
use crate::analysis_state::Status;
use crate::bars::{analyse_joined, analysis_of, clamp, push_down, Made, LENGTH};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// The sag of the end under 100 N, and how many bars there are.
fn solved(made: Made) -> (Workspace, f64, usize) {
    let mut ws = analysis_of(made);
    assert!(begin_study(&mut ws, "ana_case_frame"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values);
    };
    let sag = v.numbers["max_displacement"][0];
    let bars = &v.tables["bars"];
    assert!(bars.iter().all(|r| matches!(r[0], FormCell::Text(_))));
    assert_eq!(v.charts["stress"].len(), bars.len());
    let count = bars.len();
    (ws, sag, count)
}

#[test]
fn one_bar_and_two_joined_ones_bend_alike() {
    let (mut ws, one, count) = solved(Made::OneBody);
    assert_eq!(count, 1);
    // By beam theory with shear, steel.
    let bending = 100.0 * LENGTH.powi(3) / (3.0 * 210_000.0 * 20.0 * 1000.0 / 12.0);
    assert!((one / bending - 1.0).abs() < 0.03, "{one} for {bending}");
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Frame.1");
    }
    assert!(ws.preview.is_some());
    assert_eq!(ws.list_rows("f_ana_frame_sections").len(), 1);
    ws.cancel();
    let (_, two, count) = solved(Made::TwoBodies);
    assert_eq!(count, 2);
    assert!((two / one - 1.0).abs() < 1e-3, "{two} for {one}");
}

/// Two bars of 20 x 20 of a Frame feature, joined with a mitre and nothing said of a
/// connection: a crank of 300 by 300, held at one end, 10 N down at the other.
#[test]
fn the_bars_of_a_frame_are_joined_at_their_nodes() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let sketch = |ws: &mut Workspace, plane: &str, points: &[[f64; 2]], closed: bool| {
        ws.click_empty();
        assert!(ws.run("sketch"));
        let of = ws.cx.doc.state.features.iter();
        let plane = of.clone().find(|f| f.name == plane).unwrap().id;
        ws.click(plane, false);
        let round = points.iter().chain(points.first().filter(|_| closed));
        let points: Vec<DVec2> = round.map(|p| DVec2::from(*p)).collect();
        for w in points.windows(2) {
            assert!(ws.run("line"));
            ws.point(w[0], 1e-3);
            ws.point(w[1], 1e-3);
        }
        let made = ws.cx.active_sketch.unwrap();
        assert!(ws.run("exit_sketch"));
        ws.click_empty();
        made
    };
    let ring = [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
    let profile = sketch(&mut ws, "zx plane", &ring, true);
    let crank = [[0.0, 0.0], [300.0, 0.0], [300.0, 300.0]];
    let lines = sketch(&mut ws, "xy plane", &crank, false);
    assert!(ws.run("bar_frame"));
    ws.click(lines, false);
    crate::network_tests::choose(&mut ws, "f_frame_from", 1);
    ws.click(profile, false);
    ws.ok();
    assert_eq!(ws.error, None);
    steel(&mut ws);
    analyse_joined(&mut ws, false);
    let source = ws.cx.analysis.source.as_ref().unwrap();
    assert_eq!(source.frames.len(), 1);
    assert_eq!(
        (source.frames[0].bars.len(), source.frames[0].joints.len()),
        (2, 1)
    );
    assert!(begin_study(&mut ws, "ana_case_frame"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::ZERO, -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(300.0, 300.0, 0.0), DVec3::Y);
    ws.set_field("f_ana_force_z", FieldValue::Number(-10.0));
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values);
    };
    // Both bend, and the held one is twisted by the arm of the other.
    let (young, second, twist) = (210_000.0, 20f64.powi(4) / 12.0, 0.1406 * 20f64.powi(4));
    let bent = 10.0 * 300f64.powi(3) / (3.0 * young * second);
    let turned = 10.0 * 300f64.powi(3) / (young / 2.6 * twist);
    let sag = v.numbers["max_displacement"][0];
    let expected = 2.0 * bent + turned;
    assert!((sag / expected - 1.0).abs() < 0.03, "{sag} for {expected}");
}

/// The clamp gives way: the bar turns there by the moment over the stiffness.
#[test]
fn an_end_hinge_lets_the_held_end_turn() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.disabled_reason("ana_end_hinge").is_some());
    assert!(begin_study(&mut ws, "ana_case_frame"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    assert!(ws.run("ana_end_hinge"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.set_field("f_ana_hinge_turning", FieldValue::Number(1000.0));
    ws.ok();
    accepted(&ws);
    // It is no load.
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("add a load"), "{status}");
    push_down(&mut ws, 100.0);
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values);
    };
    let bent = 100.0 * LENGTH.powi(3) / (3.0 * 210_000.0 * 20.0 * 1000.0 / 12.0);
    let turned = 100.0 * LENGTH * LENGTH / 1e6;
    let sag = v.numbers["max_displacement"][0];
    assert!((sag / (bent + turned) - 1.0).abs() < 0.03, "{sag}");
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
}

/// The same bar followed as it bends far, and refused as a rope without that.
#[test]
fn a_bar_bends_far_and_a_rope_needs_it() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_frame"));
    ws.set_field("f_ana_far", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values);
    };
    let bending = 100.0 * LENGTH.powi(3) / (3.0 * 210_000.0 * 20.0 * 1000.0 / 12.0);
    let sag = v.numbers["max_displacement"][0];
    assert!((sag / bending - 1.0).abs() < 0.03, "{sag} for {bending}");
    assert!((v.numbers["reached"][0] - 1.0).abs() < 1e-9);
    assert!(v.tables["far_steps"].len() > 1);
    assert_eq!(v.charts["far_path"].len(), 1);

    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_frame"));
    choose(&mut ws, "f_ana_frame_as", "Rope: pulls only");
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let a = ws.cx.doc.analysis().unwrap();
    assert!(a.study(id).unwrap().solution.is_none());
}

/// Held by the soil beside it alone, a stiff bar tilts as on an even bed.
#[test]
fn a_bar_stands_in_the_ground_alone() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.disabled_reason("ana_ground").is_some());
    assert!(begin_study(&mut ws, "ana_case_frame"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_ground"));
    click_at(&mut ws, DVec3::new(0.5 * LENGTH, 10.0, 10.0), DVec3::Z);
    ws.set_field("f_ana_soil_bed", FieldValue::Number(1.0));
    ws.set_field("f_ana_soil_grip", FieldValue::Number(1.0));
    ws.set_field("f_ana_ground_level", FieldValue::Length(100.0));
    ws.ok();
    accepted(&ws);
    push_down(&mut ws, 1.0);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values);
    };
    // Four times the force over the whole bed at the loaded end.
    let sag = v.numbers["max_displacement"][0];
    let even = 4.0 / LENGTH;
    assert!((sag / even - 1.0).abs() < 0.03, "{sag} for {even}");
}

/// The bar stands on its held end in 100 mm of water: waves of 20 mm every half second push a
/// round bar of 10 mm with 0.01444244 N at most, by the closed form for a pile. A square one is
/// refused.
#[test]
fn waves_push_a_round_bar() {
    let in_waves = |round: bool| {
        let mut ws = analysis_of(Made::OneBody);
        assert!(begin_study(&mut ws, "ana_case_frame"));
        if round {
            choose(&mut ws, "f_ana_bar_section", "Round bar");
            ws.set_field("f_ana_bar_diameter", FieldValue::Length(10.0));
        }
        ws.ok();
        accepted(&ws);
        clamp(&mut ws);
        assert!(ws.run("ana_sea_waves"));
        for (key, v) in [
            ("f_ana_sea_height", FieldValue::Length(20.0)),
            ("f_ana_sea_period", FieldValue::Number(0.5)),
            ("f_ana_sea_deep", FieldValue::Length(100.0)),
            // Along X, where the bar goes.
            (
                "f_ana_sea_up",
                FieldValue::Choice {
                    options: &[],
                    selected: 2,
                },
            ),
            ("f_ana_sea_level", FieldValue::Length(100.0)),
            ("f_ana_sea_drag", FieldValue::Number(1.0)),
            ("f_ana_sea_inertia", FieldValue::Number(2.0)),
            ("f_ana_fluid_density", FieldValue::Number(1000.0)),
        ] {
            ws.set_field(key, v);
        }
        ws.ok();
        accepted(&ws);
        let id = ws.current_study().unwrap();
        ws.compute_studies(Some(id));
        ws.ok();
        ws
    };
    let ws = in_waves(false);
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("not round"), "{status}");

    let ws = in_waves(true);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values);
    };
    // Its name, then X, Y and Z.
    let FormCell::Number(across) = v.tables["reactions"][0][2] else {
        panic!("{:?}", v.tables["reactions"]);
    };
    assert!(
        (across.abs() / 0.014_442_444 - 1.0).abs() < 1e-3,
        "{across}"
    );
    assert!(solution.notes.iter().any(|n| n.contains("Sea Waves.1")));
}
