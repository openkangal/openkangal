// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Response study in the window (docs/design/wheel-response.md): the
//! quarter of a square plate of the Wheel Vibration study, turning past three
//! pads that push along its axis.

use crate::bars::analyse;
use crate::bladed_wheel_tests::{change, cut, quarter, solved, HOLE, THICK};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::pad;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

fn whole(value: i64, min: i64, max: i64) -> FieldValue {
    FieldValue::Integer { value, min, max }
}

/// The plate with its cuts, its hole held and the pads around it.
fn plate(fastest: f64) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, quarter, THICK);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.disabled_reason("ana_loads_around").is_some());
    assert!(begin_study(&mut ws, "ana_case_wheel_response"));
    ws.set_field("f_ana_wrs_sectors", whole(4, 3, 1000));
    ws.set_field("f_ana_wrs_modes", whole(2, 1, 20));
    ws.set_field("f_ana_wrs_fastest", FieldValue::Number(fastest));
    ws.set_field("f_ana_wrs_endures", FieldValue::Number(200.0));
    ws.set_field("f_ana_wrs_tensile", FieldValue::Number(500.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_sector_cuts"));
    for (at, normal) in [cut(1.0), cut(-1.0)] {
        click_at(&mut ws, at, normal);
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(HOLE, 0.0, 0.5 * THICK), -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_loads_around"));
    click_at(&mut ws, DVec3::new(25.0, 0.0, THICK), DVec3::Z);
    ws.set_field("f_ana_wrs_count", whole(3, 1, 1000));
    ws.set_field("f_ana_wrs_harmonics", whole(1, 1, 20));
    ws.set_field("f_ana_wrs_pressure", FieldValue::Number(0.01));
    ws.ok();
    accepted(&ws);
    ws
}

/// A steel plate of 80 by 80 by 10 held in the middle swings at some
/// kilohertz: three pads meet that at some 100 000 turns a minute, and none
/// below a thousand.
#[test]
fn pads_around_a_plate_shake_it_where_they_meet_its_motions() {
    let mut ws = plate(400_000.0);
    let found = solved(&mut ws);
    let rows = &found.tables["met"];
    assert!(rows.len() > 1, "no resonance below 400 000 1/min");
    assert!(found.numbers["stress"][0] > 0.0 && found.numbers["swing"][0] > 0.0);
    assert!(found.numbers["safety"][0] > 0.0);
    assert!(!found.numbers.contains_key("more"));
    // The line of what is endured and a point for each resonance.
    assert_eq!(found.charts["endurance"].len(), rows.len());

    // Twice the damping: half the swing.
    let swing = found.numbers["swing"][0];
    change(&mut ws, "f_ana_wrs_damping", FieldValue::Number(0.4));
    let calm = solved(&mut ws);
    assert!((calm.numbers["swing"][0] / swing - 0.5).abs() < 0.02);

    // Sectors that differ: one swings more, no matter which.
    change(&mut ws, "f_ana_wrs_spread", FieldValue::Number(1.0));
    let spread = solved(&mut ws);
    assert!(spread.numbers["more"][0] > 1.0);
    assert!((spread.numbers["known_most"][0] - 1.5).abs() < 1e-12);
    assert!(spread.charts.contains_key("scatter"));

    // Results opens on the worst one.
    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    ws.cancel();
}

#[test]
fn a_slow_plate_meets_nothing() {
    let mut ws = plate(1000.0);
    let found = solved(&mut ws);
    assert_eq!(found.tables["met"].len(), 1);
    assert!(!found.numbers.contains_key("stress"));
    assert!(found.said[0].text.contains("none of the motions"));
}

#[test]
fn a_sector_that_is_not_there_is_named() {
    let mut ws = plate(1000.0);
    assert!(ws.run("ana_unequal_sector"));
    ws.set_field("f_ana_wrs_sector", whole(9, 1, 1000));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang));
    assert!(status.unwrap().contains("no sector 9"));
}

/// The pads drive the wave with the turning: a damping typed for it counts,
/// and one below zero leaves no peak.
#[test]
fn a_wave_takes_the_damping_typed_for_it() {
    let mut ws = plate(400_000.0);
    let even = solved(&mut ws);
    assert!(!even.numbers.contains_key("least_damping"));
    let said = |v: &crate::analysis::FormValues, words: &str| {
        v.said.iter().any(|s| s.text.contains(words))
    };
    assert!(said(&even, "stream past the part is not computed"));

    assert!(ws.run("ana_wave_damping"), "{:?}", ws.error);
    ws.set_field_text("f_ana_wdp_rows", "1 1 0.4; 1 -1 0.1");
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    let own = solved(&mut ws);
    let part = own.numbers["swing"][0] / even.numbers["swing"][0];
    assert!((part - 0.5).abs() < 0.02, "{part}");
    assert!((own.numbers["least_damping"][0] - 0.1).abs() < 0.01);
    // Four speeds with two motions each, and a line for each motion.
    assert_eq!(own.tables["damped"].len(), 8);
    assert_eq!(own.charts["damping"].len(), 2);

    assert!(ws.run("ana_wave_damping"));
    ws.set_field_text("f_ana_wdp_rows", "1 1 -0.1");
    ws.ok();
    accepted(&ws);
    let fed = solved(&mut ws);
    assert_eq!(fed.tables["met"].len(), 1);
    assert!(said(&fed, "grows by itself") && !fed.numbers.contains_key("swing"));
}

/// The sides of the plate stand across a stream along the axis.
#[test]
fn a_stream_that_leaves_the_blade_is_refused() {
    let mut ws = plate(1000.0);
    assert!(ws.run("ana_blade_stream"), "{:?}", ws.error);
    click_at(&mut ws, DVec3::new(25.0, 0.0, THICK), DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("stands across the axis"), "{status}");
}
