// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whirls whose speeds are known in closed form, a flow round a bend that has an exact answer,
//! and rows whose work and losses follow by hand.

use super::*;

const WATER: Medium = Medium::Liquid(1000.0);
const AIR: Medium = Medium::Gas {
    cp: 1004.7,
    gamma: 1.4,
};

fn straight(z: f64, after: Option<Row>) -> Station {
    Station {
        hub: DVec2::new(0.2, z),
        casing: DVec2::new(0.4, z),
        blocked: 0.0,
        after,
    }
}

fn ring(medium: Medium, flow: f64, whirl: Span, stations: Vec<Station>) -> Plan {
    Plan {
        medium,
        flow,
        comes: Comes {
            pressure: 1e5,
            temperature: 288.15,
            whirl,
        },
        stations,
        lines: 21,
        ends: None,
        tolerance: 1e-7,
        rounds: Plan::ROUNDS,
    }
}

const AREA: f64 = std::f64::consts::PI * 0.12;

fn row(speed: f64, leaves: LeavesRow, loss: f64) -> Row {
    Row {
        speed,
        leaves,
        loss: [loss; 3],
        blades: 0,
        chord: 0.0,
    }
}

/// The whirl of 100 m/s at 0.3 m: as one over the radius the fluid goes through evenly; as the
/// radius `V² = C - 2 (w r)²`.
#[test]
fn whirls_have_the_speeds_of_their_closed_forms() {
    let four = || (0..4).map(|i| straight(0.3 * f64::from(i), None)).collect();
    let flow = 1000.0 * 150.0 * AREA;
    let free = solve(&ring(WATER, flow, [30.0; 3], four())).unwrap();
    for p in free.places.iter().flatten() {
        assert!((p.through / 150.0 - 1.0).abs() < 1e-5, "{p:?}");
    }
    let w = 100.0 / 0.3;
    let solid = [0.2, 0.3, 0.4].map(|r: f64| w * r * r);
    let mut plan = ring(WATER, flow, solid, four());
    plan.lines = 201;
    let found = solve(&plan).unwrap();
    let own = &found.places[1];
    let at = |r: f64| {
        let k = own.partition_point(|p| p.at.x < r).clamp(1, own.len() - 1);
        let (a, b) = (&own[k - 1], &own[k]);
        a.through + (r - a.at.x) / (b.at.x - a.at.x) * (b.through - a.through)
    };
    for (r, want) in [(0.2, 191.0837), (0.3, 159.3797), (0.4, 99.2286)] {
        assert!((at(r) / want - 1.0).abs() < 1e-4, "{r}: {}", at(r));
    }
    let drop = own[0].through.powi(2) - own[200].through.powi(2);
    assert!((drop / 26_666.667 - 1.0).abs() < 1e-4, "{drop}");
}

/// Between walls `r² z = 0.25` and `1` the exact flow is `Vz = 2 z`, `Vr = -r`.
#[test]
fn a_flow_that_narrows_round_a_bend_is_the_exact_one() {
    fn slope(p: DVec2) -> [f64; 2] {
        let steep = -p.x / (2.0 * p.y);
        let bends = 0.75 * p.x / (p.y * p.y);
        [steep.atan(), bends / (1.0 + steep * steep).powf(1.5)]
    }
    let stations = (0..9).map(|i| {
        let z = 1.0 + 0.125 * f64::from(i);
        Station {
            hub: DVec2::new((0.25 / z).sqrt(), z),
            casing: DVec2::new((1.0 / z).sqrt(), z),
            blocked: 0.0,
            after: None,
        }
    });
    let flow = 1000.0 * std::f64::consts::PI * 0.75 * 2.0;
    let mut plan = ring(WATER, flow, [0.0; 3], stations.collect());
    (plan.lines, plan.ends) = (9, Some(slope as Slope));
    let found = solve(&plan).unwrap();
    println!("{} rounds", found.rounds);
    for p in found.places.iter().flatten() {
        let want = (2.0 * p.at.y).hypot(p.at.x);
        assert!((p.through / want - 1.0).abs() < 2e-3, "{p:?}: {want}");
    }
}

/// A row that turns gives `w (K2 - K1)`, and a loss lowers the total pressure by its part of
/// the speed it meets.
#[test]
fn a_row_gives_its_work_and_takes_its_loss() {
    let (speed, whirl, loss) = (400.0, 9.0, 0.05);
    let own = row(speed, LeavesRow::Whirl([whirl; 3]), loss);
    let stations = vec![
        straight(0.0, None),
        straight(0.2, None),
        straight(0.4, Some(own)),
        straight(0.6, None),
    ];
    let plan = ring(WATER, 1000.0 * 60.0 * AREA, [0.0; 3], stations);
    let found = solve(&plan).unwrap();
    for (a, b) in found.places[1].iter().zip(&found.places[2]) {
        let seen = 60f64.powi(2) + (speed * a.at.x).powi(2);
        let want = 1e5 + 1000.0 * (speed * whirl - 0.5 * loss * seen);
        // The lines move a little across the row: the loss is that of the line's own place.
        assert!(
            (b.total_pressure / want - 1.0).abs() < 1e-3,
            "{b:?}: {want}"
        );
    }
    let read = &found.rows(&plan)[0];
    assert!((read.work / (speed * whirl) - 1.0).abs() < 1e-9);
    assert!((read.power / (speed * whirl * plan.flow) - 1.0).abs() < 1e-9);
    assert!(read.efficiency.unwrap() < 1.0);
}

/// A gas: the total temperature rises by work over heat capacity, without losses the pressure
/// by its power; what an angle asks for is met.
#[test]
fn a_gas_is_pressed_together_without_losses() {
    let (speed, angle) = (500.0, -0.6);
    let stations = vec![
        straight(0.0, None),
        straight(0.2, None),
        straight(0.4, Some(row(speed, LeavesRow::Angle([angle; 3]), 0.0))),
        straight(0.6, None),
    ];
    let plan = ring(AIR, 45.0, [0.0; 3], stations);
    let found = solve(&plan).unwrap();
    for (a, b) in found.places[1].iter().zip(&found.places[2]) {
        let turned = b.seen(speed).atan2(b.through);
        assert!((turned - angle).abs() < 1e-6, "{turned}");
        let work = speed * b.at.x * b.around;
        let warmer = b.total_temperature - a.total_temperature;
        assert!((warmer * 1004.7 / work - 1.0).abs() < 1e-6);
        let ratio = (b.total_temperature / a.total_temperature).powf(3.5);
        assert!((b.total_pressure / a.total_pressure / ratio - 1.0).abs() < 1e-9);
    }
    let best = found.rows(&plan)[0].efficiency.unwrap();
    assert!((best - 1.0).abs() < 1e-6, "{best}");
    // What passes is what was asked for.
    let own = &found.places[2];
    let strips = own.windows(2).map(|w| {
        let of = |p: &Place| p.density * p.through * p.at.x;
        0.5 * (of(&w[0]) + of(&w[1])) * (w[1].at.x - w[0].at.x)
    });
    let passes = std::f64::consts::TAU * strips.sum::<f64>();
    // The lines lean a little; that is not counted here.
    assert!((passes / 45.0 - 1.0).abs() < 5e-3, "{passes}");
}

#[test]
fn more_than_the_ring_can_pass_is_refused() {
    let four = |n: i32| (0..n).map(|i| straight(0.3 * f64::from(i), None)).collect();
    // Air of 1 bar and 288.15 K chokes at 0.0404184 sqrt(1/K) of pressure over root of
    // temperature: 238.1 kg/(s m²).
    let why = solve(&ring(AIR, 100.0, [0.0; 3], four(3))).unwrap_err();
    let Refused::Choked(0, most) = why else {
        panic!("{why:?}");
    };
    assert!((most / (238.1 * AREA) - 1.0).abs() < 2e-3, "{most}");
    // So strong a whirl leaves nothing for the way through at the casing.
    let solid = [0.2, 0.3, 0.4].map(|r: f64| 300.0 * r * r);
    let why = solve(&ring(WATER, 1000.0 * 20.0 * AREA, solid, four(3))).unwrap_err();
    assert!(matches!(why, Refused::RunsBack(0, _)), "{why:?}");
}
