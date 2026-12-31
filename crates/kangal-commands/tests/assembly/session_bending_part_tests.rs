// SPDX-License-Identifier: AGPL-3.0-or-later
//! Condensed Part study in the window (docs/design/condensed-parts.md): the
//! rod of the slider-crank, brought down to its two eyes, bends in the
//! Mechanism study.

use super::kinematics_tests::slider_crank_of;
use super::mechanism_case_tests::{choose, in_steel, joint, number, plate, solved, SPEED};
use crate::command::FieldValue;
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::naming::SubRef;
use crate::workspace::Workspace;
use kangal_kernel::surface::Surface;
use kangal_motion::hand::SliderCrank;
use std::f64::consts::TAU;

/// Where the eyes of the rod are along the first axis.
const EYES: [f64; 2] = [30.0, 130.0];

/// Clicks the wall of the eye of the rod at `at`. No other part has two holes
/// of 4 mm.
fn click_eye(ws: &mut Workspace, at: f64) {
    let eye = |s: &Surface| match s {
        Surface::Cylinder(c) if (c.radius - 4.0).abs() < 1e-6 => Some(c.frame.origin.x),
        _ => None,
    };
    let found = ws.cx.build.shapes.iter().find_map(|shape| {
        let all = shape.solid.faces.iter().enumerate();
        let eyes: Vec<(usize, f64)> = all
            .filter_map(|(i, f)| Some((i, eye(&f.surface)?)))
            .collect();
        let has = |x: f64| eyes.iter().any(|e| (e.1 - x).abs() < 1e-6);
        let own = eyes.iter().filter(|e| (e.1 - at).abs() < 1e-6);
        let own: Vec<usize> = own.map(|e| e.0).collect();
        (has(EYES[0]) && has(EYES[1])).then_some((shape.feature, own))
    });
    let (feature, faces) = found.expect("the rod");
    for face in faces {
        ws.click_sub(feature, SubRef::Face(face), false);
    }
}

/// The slider-crank with a Condensed Part study that keeps the eyes `kept`,
/// computed.
fn condensed(kept: &[f64]) -> (Workspace, crate::analysis::FormValues) {
    let (mut ws, _) = slider_crank_of(&in_steel);
    ws.click_empty();
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    assert!(ws.disabled_reason("ana_kept_place").is_some());
    assert!(begin_study(&mut ws, "ana_case_condensed"), "{:?}", ws.error);
    ws.ok();
    assert_eq!(ws.error, None);
    for at in kept {
        assert!(ws.run("ana_kept_place"), "{:?}", ws.error);
        click_eye(&mut ws, *at);
        // `solved` closes the last one.
        if at != kept.last().unwrap() {
            ws.ok();
            assert_eq!(ws.error, None);
        }
    }
    let found = solved(&mut ws);
    (ws, found)
}

/// Opens a Mechanism study in which the crank turns evenly and the rod bends.
fn turning(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_mechanism"), "{:?}", ws.error);
    let rows = ws.list_rows("f_ana_feed_condensed").len();
    assert_eq!(rows, 2, "none and the condensed rod");
    let selected = Some(1);
    ws.set_field("f_ana_feed_condensed", FieldValue::List { rows, selected });
    number(ws, "f_ana_mec_time", 0.1);
    choose(ws, "f_ana_mec_down", 0);
    joint(ws, "Revolute.1");
    choose(ws, "f_ana_mec_moves", 1);
    number(ws, "f_ana_mec_turn_speed", SPEED);
}

#[test]
fn a_rod_that_bends_a_little_needs_nearly_the_torque_of_a_stiff_one() {
    let (mut ws, part) = condensed(&EYES);
    assert_eq!(part.tables["places"].len(), 2);
    assert!(part.numbers["kept"][0] >= 12.0);
    assert!(part.numbers["kept"][0] < part.numbers["before"][0]);
    // Three stiff ways and turns are no motions: the first one bends it flat.
    assert!((500.0..5000.0).contains(&part.numbers["lowest"][0]));
    let file = part.file.as_ref().unwrap();
    assert_eq!(file.known(), Some("mtx"));
    let read = kangal_condensed::Stored::read(&file.text).unwrap();
    assert_eq!(read.places.len(), 2);
    let bends = read.bending.as_ref().unwrap();

    let density = crate::material::builtin("Steel").unwrap().density * 1e-12;
    let [rod_mass, rod_inertia] = plate([120.0, 16.0], &[[50.0, 4.0], [-50.0, 4.0]], density);
    assert!((bends.mass / rod_mass - 1.0).abs() < 0.01);

    turning(&mut ws);
    let v = solved(&mut ws);
    let formula = SliderCrank {
        crank: 30.0,
        rod: 100.0,
        speed: SPEED * TAU / 60.0,
        slider_mass: plate([40.0, 40.0], &[[0.0, 4.0]], density)[0],
        rod_mass,
        rod_inertia,
    };
    let course = &v.charts["drive_torque"][0].1;
    let want = |t: f64| formula.torque(formula.speed * t) / 1000.0;
    let most = course.iter().map(|p| want(p[0]).abs()).fold(0.0, f64::max);
    // It starts unbent; by then what that set swinging has died away.
    for [t, torque] in course.iter().filter(|p| p[0] > 0.07) {
        let off = (torque - want(*t)).abs();
        assert!(off < 0.05 * most, "{torque} for {} at {t}", want(*t));
    }
    let bent = v.numbers["bent"][0];
    assert!(bent > 0.0 && bent < 0.1, "{bent}");
    assert_eq!(v.charts["bent"].len(), 2);
}

#[test]
fn a_joint_without_a_kept_place_is_named() {
    let (mut ws, _) = condensed(&EYES[..1]);
    turning(&mut ws);
    ws.ok();
    assert_eq!(ws.error, None);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(
        status.contains("Revolute.3 is on no kept place"),
        "{status}"
    );
}
