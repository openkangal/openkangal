// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pulses, presses, guides and blows against closed forms and sums worked out
//! apart.

use kangal_boards::plate::{Hold, Plate};
use kangal_boards::pressed::Press;
use kangal_boards::shaking::{limit, Style};
use kangal_boards::shock::{struck, Blow, ONCE};
use kangal_boards::*;

fn never() -> bool {
    false
}

fn near(got: f64, want: f64, by: f64) {
    assert!((got / want - 1.0).abs() < by, "{got} for {want}");
}

/// 20 K/W from the junction to a wall, 1.5 J/K, 2 W for 30 s of every 90 s:
/// `R P (1 - e^(-on/RC)) / (1 - e^(-T/RC))`.
#[test]
fn a_part_that_is_switched_on_and_off() {
    let sheet = Sheet::even(
        vec![Layer {
            thickness: 0.035,
            share: 0.3,
            copper: Copper::Tracks,
        }],
        1.6,
        [8e-4, 3e-4],
    )
    .unwrap();
    let board = Board {
        grid: Grid::over(&Outline::rectangle(40.0, 40.0), 8).unwrap(),
        sheet,
        copper: Vec::new(),
        vias: Vec::new(),
        parts: vec![Part {
            name: "U1".into(),
            place: Rect {
                middle: [20.0, 20.0],
                size: [10.0, 10.0],
                turned: 0.0,
            },
            side: Side::Top,
            // The mean.
            power: 2.0 / 3.0,
            to_board: 1e6,
            to_case: 12.0,
            top: Top::Wall {
                filler: 8.0,
                at: 300.0,
            },
        }],
    };
    let still = Surroundings {
        air: Air::Film(0.0),
        around: 300.0,
        emissivity: 0.0,
    };
    let own = [Some(Pulse {
        on: 30.0,
        every: 90.0,
    })];
    let r = pulse(&board, &still, &own, &[1.5], 2e-3, &never).unwrap();
    near(r.hottest.parts[0].junction - 300.0, 26.6096, 3e-3);
    near(r.lowest[0] - 300.0, 3.6012, 1e-2);
    assert_eq!(r.times.len(), r.courses[0].len());
    near(r.times[r.times.len() - 1], 90.0, 1e-12);
    // The case follows with the share of the filler.
    let case = r.hottest.parts[0].case - 300.0;
    near(case, 26.6096 * 8.0 / 20.0, 3e-3);

    let always = [Some(Pulse {
        on: 90.0,
        every: 90.0,
    })];
    assert!(pulse(&board, &still, &always, &[1.5], 2e-3, &never).is_err());
    assert!(pulse(&board, &still, &[None], &[1.5], 2e-3, &never).is_err());
}

fn plate(size: [f64; 2], cells: usize, young: f64, poisson: f64) -> Plate {
    Plate {
        grid: Grid::over(&Outline::rectangle(size[0], size[1]), cells).unwrap(),
        thickness: 1.6,
        young,
        poisson,
        mass: 1.6 * 1.85e-6,
        loads: Vec::new(),
    }
}

/// The two edges across the first axis, and the others too with `all`.
fn edges(size: [f64; 2], all: bool, turning: f64) -> Hold {
    let mut places = Vec::new();
    for i in 0..=200 {
        let s = f64::from(i) / 200.0;
        places.extend([[0.0, s * size[1]], [size[0], s * size[1]]]);
        if all {
            places.extend([[s * size[0], 0.0], [s * size[0], size[1]]]);
        }
    }
    Hold {
        places,
        clamped: false,
        turning,
    }
}

/// 10 N on 2 by 2 mm in the middle of a board on its four edges, against the
/// double sum of sines.
#[test]
fn a_needle_bends_a_board() {
    let size = [100.0, 100.0];
    let p = plate(size, 50, 20_000.0, 0.15);
    let needle = Press {
        middle: [50.0, 50.0],
        size: 2.0,
        force: 10.0,
    };
    let bent = p.pressed(&[edges(size, true, 0.0)], &[needle], &never);
    let bent = bent.unwrap();
    // The middle of 51 by 51 corners.
    let down = bent.corners()[25 * 51 + 25].unwrap();
    near(down, -0.165_918, 1e-2);
    // Right under it the peak needs finer cells than these.
    near(bent.strain([50.0, 50.0]), 396.48e-6, 0.12);
    near(bent.strain([70.0, 60.0]), 130.03e-6, 2e-2);
    let part = Rect {
        middle: [60.0, 50.0],
        size: [20.0, 20.0],
        turned: 0.0,
    };
    assert!(bent.strain_at(&part) >= bent.strain([70.0, 60.0]) - 1e-12);

    let beside = Press {
        middle: [150.0, 50.0],
        ..needle
    };
    assert!(p
        .pressed(&[edges(size, true, 0.0)], &[beside], &never)
        .is_err());
    assert!(p.pressed(&[], &[needle], &never).is_err());
}

/// A strip between two guides of the stiffness k: its frequency over that of
/// loose edges, for k L / B = 1, 10 and 100.
#[test]
fn guides_that_give_way() {
    let size = [120.0, 12.0];
    let p = plate(size, 40, 20_000.0, 0.0);
    let bending = 20_000.0 * 1.6f64.powi(3) / 12.0;
    let lowest = |turning: f64| {
        let hold = [edges(size, false, turning)];
        p.swings(&hold, 1, &never).unwrap().frequencies[0]
    };
    let loose = lowest(0.0);
    for (times, want) in [(1.0, 1.170_45), (10.0, 1.749_77), (100.0, 2.182_64)] {
        near(lowest(times * bending / size[0]) / loose, want, 1e-3);
    }
}

/// A blow much longer than a swing is a push at rest: the bow follows from
/// the largest acceleration alone.
#[test]
fn a_blow_bows_the_board() {
    let size = [100.0, 100.0];
    let p = plate(size, 20, 20_000.0, 0.15);
    let s = p.swings(&[edges(size, true, 0.0)], 1, &never).unwrap();
    let part = Rect {
        middle: [50.0, 50.0],
        size: [30.0, 30.0],
        turned: 0.0,
    };
    let outline = Outline::rectangle(size[0], size[1]);
    let run = |size: f64, long: f64| {
        let blow = Blow { size, long };
        struck(
            &s,
            &outline,
            1.6,
            &[(part, Style::Balls)],
            &blow,
            0.05,
            &never,
        )
        .unwrap()
    };
    let slow = run(20.0, 60.0 / s.frequencies[0]);
    // One motion of a plate: (4/π)² of the frame in its middle.
    let push = 1.621 * 20.0 * 9806.65 / (2.0 * std::f64::consts::PI * s.frequencies[0]).powi(2);
    let middle = slow.heights[10 * 20 + 10];
    near(middle, push, 2e-2);
    let struck = slow.parts[0];
    near(
        struck.limit,
        ONCE * limit(Style::Balls, 100.0, 1.6, 30.0),
        1e-12,
    );
    assert!(struck.bow > 0.8 * middle && struck.bow < 1.02 * middle);
    // Twice the blow bows twice as far, a shorter one of the length of a swing
    // more than a slow one.
    near(
        run(40.0, 60.0 / s.frequencies[0]).parts[0].bow,
        2.0 * struck.bow,
        1e-9,
    );
    assert!(run(20.0, 0.8 / s.frequencies[0]).parts[0].bow > 1.4 * struck.bow);
}
