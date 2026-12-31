// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas that is shut in presses back.

use super::*;
use crate::two::Cushion;
use crate::{FlowError, Shape};

const AROUND: f64 = 101_325.0;

fn between(low: f64, high: f64) -> Filled {
    Filled::Inside(Shape::Box {
        low: DVec3::new(low, -1.0, -1.0),
        high: DVec3::new(high, 1.0, 1.0),
    })
}

/// 2 m of water in a pipe over 0.5 m of shut in air, without weight. The air outside presses
/// 2 kPa more from the start on, so the water swings about a new place with
/// `omega = √(n p / (density L L0))`, both at that place.
#[test]
fn a_column_swings_on_a_pocket_of_gas() {
    let mesh = box_of([104, 1, 1], DVec3::new(2.6, 0.025, 0.025));
    for power in [1.0, 1.4] {
        let mut case = water(vec![between(0.5, 2.5)]);
        case.liquid.density = 998.0;
        case.pulls.weight = DVec3::ZERO;
        case.ends = vec![(Place::Side(1), End::Open(2000.0))];
        case.cushion = Some(Cushion {
            around: AROUND,
            power,
        });
        let pressure = AROUND + 2000.0;
        let long = 0.5 * (AROUND / pressure).powf(1.0 / power);
        let omega = (power * pressure / (998.0 * 2.0 * long)).sqrt();
        let period = 2.0 * std::f64::consts::PI / omega;
        let runs = Runs {
            time: 2.6 * period,
            samples: 520,
            ..Runs::default()
        };
        let out = run(&mesh, &case, runs);
        // The pocket is that long at rest; its volume swings about it.
        let area = 0.025 * 0.025;
        let off: Vec<(f64, f64)> = (out.samples.iter())
            .map(|s| (s.time, s.pockets[0][0] / area - long))
            .collect();
        let crossings: Vec<f64> = (off.windows(2))
            .filter(|w| w[0].1 * w[1].1 < 0.0)
            .map(|w| w[0].0 - w[0].1 * (w[1].0 - w[0].0) / (w[1].1 - w[0].1))
            .collect();
        let told = 2.0 * (crossings[4] - crossings[0]) / 4.0;
        assert!((told / period - 1.0).abs() < 0.02, "{told} {period}");
        // Volume and pressure keep to their law at every moment.
        for s in &out.samples {
            let [volume, over] = s.pockets[0];
            let law = AROUND * (0.5 * area / volume).powf(power) - AROUND;
            assert!((over - law).abs() < 1e-3 * AROUND, "{over} {law}");
        }
    }
}

/// Water let into a closed tank: the gas gives way until what came in is its loss.
#[test]
fn a_closed_tank_can_be_filled_against_its_gas() {
    let mesh = box_of([8, 1, 16], DVec3::new(0.1, 0.0125, 0.2));
    let whole = 0.1 * 0.0125 * 0.2;
    let mut case = water(vec![below(0.1)]);
    let enters = End::Passes {
        volume: 0.25 * whole,
        liquid: 1.0,
        from: 0.0,
        to: 1.0,
    };
    // From below.
    case.ends = vec![(Place::Side(4), enters)];
    let runs = Runs {
        time: 1.2,
        ..Runs::default()
    };
    let refused = solve_two(&mesh, &case, &runs, &|| false, &mut |_| ()).unwrap_err();
    assert!(matches!(refused, FlowError::Unbalanced(_)));
    case.cushion = Some(Cushion {
        around: AROUND,
        power: 1.0,
    });
    let out = run(&mesh, &case, runs);
    let last = out.samples.last().unwrap();
    // In the first step the water still rests, and nothing comes in: less than 2 ms of 1 s.
    let came = last.liquid / whole - 0.75;
    assert!(came < 1e-6 && came > -0.002 * 0.25, "{}", last.liquid);
    // Half of its volume, twice its pressure.
    let [volume, over] = last.pockets[0];
    assert!((volume / whole - 0.25).abs() < 1e-3, "{volume}");
    assert!((over / AROUND - 1.0).abs() < 0.01, "{over}");
    assert!(out.lost < 1e-9, "{}", out.lost);
    // Without gas there is nothing that gives way.
    case.start = vec![below(1.0)];
    let full = solve_two(&mesh, &case, &runs, &|| false, &mut |_| ()).unwrap_err();
    assert!(matches!(full, FlowError::Unbalanced(_)));
}

/// Still water under shut in gas stays still, and the walls bear nothing new.
#[test]
fn still_water_under_shut_in_gas_stays_still() {
    let mesh = box_of([10, 1, 10], DVec3::new(0.1, 0.01, 0.1));
    let mut case = water(vec![below(0.0537)]);
    case.cushion = Some(Cushion {
        around: AROUND,
        power: 1.4,
    });
    let runs = Runs {
        time: 0.3,
        ..Runs::default()
    };
    let last = run(&mesh, &case, runs).samples.pop().unwrap();
    assert!(last.fastest < 1e-4, "{}", last.fastest);
    assert_eq!(last.pockets.len(), 1);
    assert!(last.pockets[0][1].abs() < 5.0, "{:?}", last.pockets);
}
