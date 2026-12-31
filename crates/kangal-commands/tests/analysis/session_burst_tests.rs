// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burst Speed study in the window (docs/design/burst.md): a flywheel with a bore
//! against closed forms, and the same one carrying blades.

use crate::analysis::{FormValues, Weight};
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::fatigue_tests::material;
use crate::results_tests::set_choice;
use crate::rings::{number, ring, solved};
use crate::session::Session;
use crate::static_case_tests::{accepted, solve};
use glam::DVec2;
use kangal_matdata::{builtin, ROOM_TEMPERATURE};

const STEEL: &str = "Steel S355";
const RADII: [f64; 2] = [15.0, 60.0];
const THICK: f64 = 10.0;
/// 1/min.
const SPEED: f64 = 12_000.0;

fn turned(more: impl FnOnce(&mut Session)) -> FormValues {
    let mut ws = ring(RADII, THICK, more, 6.0);
    material(&mut ws, STEEL);
    assert!(ws.run("ana_rotation"));
    set_choice(&mut ws, "f_ana_axis", "ana_dir_z");
    number(&mut ws, "f_ana_speed", SPEED);
    ws.ok();
    accepted(&ws);
    solve(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_burst"));
    ws.ok();
    accepted(&ws);
    solved(&mut ws)
}

fn near(v: &FormValues, id: &str, want: f64, within: f64) {
    let got = v.numbers[id][0];
    assert!((got / want - 1.0).abs() < within, "{id}: {got} for {want}");
}

#[test]
fn a_flywheel_yields_and_bursts_at_its_speeds() {
    let v = turned(|_| ());
    let data = builtin::find(STEEL).unwrap();
    let tensile = data.tensile_strength_at(ROOM_TEMPERATURE).unwrap();
    let yields = data.yield_strength_at(ROOM_TEMPERATURE).unwrap();
    let turn = SPEED * std::f64::consts::PI / 30.0;
    // t/mm³ and 1/s² give MPa with mm.
    let pull = data.density_at(ROOM_TEMPERATURE).unwrap() * 1e-3 * turn * turn;
    let [a, b] = RADII;
    let hoop = pull * (b.powi(3) - a.powi(3)) / (3.0 * (b - a));
    near(&v, "section", THICK * (b - a), 1e-3);
    near(&v, "mean_hoop", hoop, 0.01);
    near(&v, "burst_times", (0.75 * tensile / hoop).sqrt(), 0.01);
    // A thin disc, at its bore, with a Poisson's ratio of 0.3.
    let bore = 0.25 * pull * (3.3 * b * b + 0.7 * a * a);
    near(&v, "yield_times", (yields / bore).sqrt(), 0.04);
    near(&v, "bore_speed", v.numbers["yield_speed"][0], 1e-9);
    assert!(v.said.iter().any(|n| n.weight == Weight::Good));
    assert!(v.said.iter().all(|n| n.weight != Weight::Critical));
    assert_eq!(v.tables["bodies"].len(), 1);
}

/// Blades pull at the ring and do not hold it.
#[test]
fn blades_lower_the_burst_speed_and_add_no_section() {
    let blades = |s: &mut Session| {
        let both = |s: &mut Session| {
            rectangle(DVec2::new(30.0, -3.0), DVec2::new(55.0, 3.0))(s);
            rectangle(DVec2::new(-55.0, -3.0), DVec2::new(-30.0, 3.0))(s);
        };
        pad(s, true, both, 20.0);
    };
    let (bare, bladed) = (turned(|_| ()), turned(blades));
    near(&bladed, "section", bare.numbers["section"][0], 1e-3);
    // Two blades of 6 by 25 by 20 at 42.5 mm: each side of a cut carries
    // their pull over pi.
    let turn = SPEED * std::f64::consts::PI / 30.0;
    let more = 2.0 * 6.0 * 25.0 * 20.0 * 42.5 * 7.85e-9 * turn * turn;
    let more = more / (2.0 * std::f64::consts::PI) / bare.numbers["section"][0];
    let hoop = bare.numbers["mean_hoop"][0] + more;
    near(&bladed, "mean_hoop", hoop, 0.01);
    assert!(bladed.numbers["burst_speed"] < bare.numbers["burst_speed"]);
}
