// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft Not Round study in the window (docs/design/uneven-shaft.md): a shaft
//! with a flat middle between two round seats on stiff bearings.

use crate::analysis::{FormValues, Values, Weight};
use crate::bars::analyse;
use crate::bolted_joint::steel;
use crate::command::FieldValue;
use crate::common::products::{circle, pad};
use crate::common::studies::begin_study;
use crate::rotor_tests::{click_seat, solution_of};
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec2;

/// Radius and length of the seats, and the middle: wide, thick, long.
const SEAT: [f64; 2] = [6.0, 20.0];
const FLAT: [f64; 3] = [20.0, 12.0, 160.0];

fn flat(s: &mut Session) {
    assert!(s.run("profile"));
    let [x, y] = [0.5 * FLAT[0], 0.5 * FLAT[1]];
    for (x, y) in [(-x, -y), (x, -y), (x, y), (-x, y), (-x, -y)] {
        s.point(DVec2::new(x, y), 0.01);
    }
}

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn running(speed: f64, most: f64) -> FormValues {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, circle(DVec2::ZERO, SEAT[0]), SEAT[1]);
    pad(&mut ws, true, flat, FLAT[2]);
    pad(&mut ws, true, circle(DVec2::ZERO, SEAT[0]), SEAT[1]);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_uneven_shaft"));
    number(&mut ws, "f_ana_ush_running", speed);
    number(&mut ws, "f_ana_ush_most", most);
    ws.ok();
    accepted(&ws);
    let whole = FLAT[2] + 2.0 * SEAT[1];
    for z in [0.5 * SEAT[1], whole - 0.5 * SEAT[1]] {
        assert!(ws.run("ana_shaft_bearing"));
        click_seat(&mut ws, z);
        number(&mut ws, "f_ana_bearing_stiffness", 1e5);
        ws.ok();
        accepted(&ws);
    }
    match solution_of(&mut ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_flat_shaft_swings_up_between_two_speeds() {
    let slow = running(1000.0, 100_000.0);
    let of = |v: &FormValues, id: &str| v.numbers[id][0];
    // The second moments go as the squares of the sides.
    let want = (FLAT[0] / FLAT[1]).powi(2) - 1.0;
    let got = of(&slow, "off_round");
    assert!((got / want - 1.0).abs() < 0.01, "{got} for {want}");
    assert_eq!(of(&slow, "running_growth"), 0.0);
    let band = [of(&slow, "band_from"), of(&slow, "band_to")];
    assert!(1000.0 < band[0] && 1.05 * band[0] < band[1], "{band:?}");
    // The weight shakes it below its critical speed, near half of it when almost round.
    let half = of(&slow, "weight_speed") / band[0];
    assert!((0.4..1.0).contains(&half), "{half}");

    let inside = running(0.5 * (band[0] + band[1]), 100_000.0);
    assert!(of(&inside, "running_growth") > 0.0);
    assert!(inside.said.iter().any(|s| s.weight == Weight::Critical));
}
