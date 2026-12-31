// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of blades one behind the other (docs/design/blade-passage.md).

mod paddles;

use glam::DVec3;
use kangal_analysis::flow::{
    compute_rows, Cells, Fluid, Gas, Leaves, Pressed, RingCase, RowsOutcome, Stirred,
};
use kangal_analysis::{AnalysisError, Watch};
use kangal_geom::brep::Solid;
use paddles::{paddles, BLADES, HUB, TIP};
use std::f64::consts::PI;

const LONG: f64 = 40.0;

fn case(wheel: &Solid, speed: f64) -> RingCase<'_> {
    RingCase {
        bodies: vec![wheel],
        still: vec![false],
        fluid: Fluid::WATER,
        through: DVec3::ZERO,
        axis: DVec3::Z,
        speed,
        blades: BLADES,
        along: true,
        leaves: Leaves::Along,
        before: 0.4,
        behind: 0.8,
        cut: [None; 2],
        gap: 0.3,
        gap_cells: 4,
        hub_goes_on: true,
        flows: Vec::new(),
        pressed: None,
        swirl: 0.0,
        turbulence: Stirred::Told,
        cells: Cells {
            size: Some(2.5),
            ..Cells::default()
        },
        rounds: 800,
    }
}

fn computed<'a>(cases: &[RingCase<'a>], speeds: &[f64]) -> Result<RowsOutcome<'a>, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let out = compute_rows(cases, speeds, &mut watch);
    for p in out.iter().flat_map(|o| &o.points) {
        println!(
            "{} of the speed: {} kg/s, rise {} Pa, ratio {:?}, {} W, efficiency {:?}, off {}",
            p.part, p.mass, p.rise, p.ratio, p.power, p.efficiency, p.off
        );
        for r in &p.rows {
            println!(
                "  {} m³/s, {} W, {} N m, leaves at {}, {:?}",
                r.flow, r.power, r.torque, r.leaves_at, r.moments
            );
        }
        println!("  {:?}", p.balances());
    }
    out
}

/// A wheel makes water turn with it, straight vanes behind it take the turning away
/// again; the vanes take no power. Given in the wrong order the rows are put right.
#[test]
#[ignore = "open: the vanes take 0.060 of the 0.083 N m the wheel gives (docs/BACKLOG.md)"]
fn vanes_straighten_what_a_wheel_turns() {
    let (wheel, vanes) = (paddles(0.0, LONG), paddles(LONG + 8.0, LONG));
    let speed = 1.0 / (1e-3 * TIP);
    let through = 2.0 * PI * (TIP * TIP - HUB * HUB) * 1e-6;
    let mut cases = vec![case(&vanes, 0.0), case(&wheel, speed)];
    for c in &mut cases {
        c.flows = vec![through];
    }
    let out = computed(&cases, &[1.0]).unwrap();
    assert_eq!(out.rows.iter().map(|r| r.case).collect::<Vec<_>>(), [1, 0]);
    assert_eq!(out.bodies.len(), 2);
    assert_eq!(out.skins.of_bodies.len(), 2);
    let p = &out.points[0];
    assert!(p.agree, "{}", p.off);
    assert_eq!(p.on_skin.pressure.len(), out.skins.nodes.len());
    assert!(p.room.is_sound());
    let [turns, stands] = &p.rows[..] else {
        panic!("{} rows", p.rows.len());
    };
    assert!((stands.flow / turns.flow - 1.0).abs() < 0.01);
    let mean = 0.5 * (TIP * TIP + HUB * HUB) * 1e-6;
    let power = Fluid::WATER.density * through * speed * speed * mean;
    assert!((p.power / power - 1.0).abs() < 0.15, "{} {power}", p.power);
    assert_eq!(stands.power, 0.0);
    assert!(turns.leaves_at > 0.2, "{}", turns.leaves_at);
    assert!(stands.leaves_at.abs() < 0.08, "{}", stands.leaves_at);
    // The vanes take up the moment the wheel gives the water.
    let both = [stands.torque, turns.torque];
    assert!((both[0] / both[1] + 1.0).abs() < 0.15, "{both:?}");
}

/// The same with air that is pressed together, at two speeds: what warms it is the
/// power, and slower wheels press less.
#[test]
#[ignore = "open: the rows do not come to agree, 1.6 is left (docs/BACKLOG.md)"]
fn a_gas_goes_through_two_rows() {
    let (wheel, vanes) = (paddles(0.0, LONG), paddles(LONG + 8.0, LONG));
    let gas = Pressed {
        gas: Gas::AIR,
        pressure: 1e5,
        temperature: 293.15,
        behind: vec![9.9e4],
        walls: None,
        blows: Vec::new(),
    };
    let mut cases = vec![case(&wheel, 100.0 / (1e-3 * TIP)), case(&vanes, 0.0)];
    for c in &mut cases {
        c.fluid = Fluid {
            density: gas.pressure / (gas.gas.gas_constant * gas.temperature),
            ..Fluid::AIR
        };
        c.pressed = Some(gas.clone());
        c.cells.size = Some(3.0);
    }
    let out = computed(&cases, &[1.0, 0.7]).unwrap();
    let [fast, slow] = &out.points[..] else {
        panic!("{} points", out.points.len());
    };
    for p in [fast, slow] {
        assert!(p.agree, "{}", p.off);
        let [a, b] = [&p.rows[0], &p.rows[1]].map(|r| r.pressed.unwrap());
        let warmer = b.total[1][1] - a.total[0][1];
        let should = p.power / (p.mass * Gas::AIR.heat_capacity);
        assert!((warmer / should - 1.0).abs() < 0.1, "{warmer} {should}");
        assert!((b.mass / a.mass - 1.0).abs() < 0.01);
    }
    assert!(slow.power / slow.mass < 0.6 * fast.power / fast.mass);
}

#[test]
fn rows_that_reach_into_each_other_are_refused() {
    let (one, other) = (paddles(0.0, LONG), paddles(LONG - 5.0, LONG));
    let mut cases = vec![case(&one, 10.0), case(&other, 0.0)];
    for c in &mut cases {
        c.flows = vec![1e-3];
    }
    let why = |c: &[RingCase]| match computed(c, &[1.0]) {
        Err(AnalysisError::Condition(why)) => why,
        other => panic!("{:?}", other.err()),
    };
    assert!(why(&cases).contains("5.00 mm before"), "{}", why(&cases));
    assert!(matches!(
        computed(&cases[..0], &[1.0]),
        Err(AnalysisError::BadInput(_))
    ));
}
