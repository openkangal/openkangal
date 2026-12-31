// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water that falls, runs out and runs in.

use super::*;

/// J. C. Martin, W. J. Moyce, An experimental study of the collapse of liquid columns on a
/// rigid horizontal plane, Phil. Trans. R. Soc. A 244 (1952), table 2: a column twice as high
/// as wide, the place of the front by the width and the time by √(a / 2g).
const FRONT: [[f64; 2]; 9] = [
    [1.44, 1.19],
    [1.67, 1.43],
    [1.89, 1.64],
    [2.33, 2.01],
    [2.78, 2.38],
    [3.22, 2.72],
    [3.44, 2.91],
    [3.67, 3.04],
    [4.11, 3.37],
];

/// Table 6 there: the height of the column by that at the start, and the time by √(a / g). The
/// time counts from the current that melted the wax of the sheet; the water moved at 0.16.
const TOP: [[f64; 2]; 6] = [
    [0.89, 0.77],
    [0.78, 1.08],
    [0.67, 1.46],
    [0.56, 1.84],
    [0.44, 2.21],
    [0.33, 2.70],
];

/// The front runs as fast as measured. It sets off a little earlier, since in the experiment a
/// sheet was drawn away first.
#[test]
fn a_column_that_collapses_runs_as_measured() {
    let a = 0.05715;
    let (wide, high) = (5.0 * a, 2.5 * a);
    let mesh = box_of([100, 1, 50], DVec3::new(wide, a / 20.0, high));
    let column = Filled::Inside(crate::Shape::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::new(a, 1.0, 2.0 * a),
    });
    let unit = (a / (2.0 * G)).sqrt();
    let runs = Runs {
        time: 3.9 * unit,
        moments: 196,
        samples: 195,
        ..Runs::default()
    };
    let out = run(&mesh, &water(vec![column]), runs);
    let front = |m: &crate::two::Moment| {
        let wet = (m.share.iter().zip(&mesh.centre)).filter(|(s, _)| **s > 0.5);
        wet.map(|(_, c)| c.x + 0.5 * wide / 100.0)
            .fold(0.0, f64::max)
            / a
    };
    let at = |place: f64| {
        let m = out.moments.iter().find(|m| front(m) >= place).unwrap();
        m.time / unit
    };
    let ahead: Vec<f64> = FRONT.iter().map(|[z, t]| t - at(*z)).collect();
    println!("ahead {ahead:?}, {} steps", out.steps);
    assert!(ahead.iter().all(|t| (-0.1..0.45).contains(t)), "{ahead:?}");
    let (first, last) = (FRONT[0], FRONT[8]);
    let speed = (at(last[0]) - at(first[0])) / (last[1] - first[1]);
    assert!((speed - 1.0).abs() < 0.1, "{speed} of the measured time");
    let top = |m: &crate::two::Moment| {
        let own = (m.share.iter().zip(&mesh.centre)).filter(|(_, c)| c.x < 0.01 * wide);
        own.map(|(s, _)| f64::from(*s)).sum::<f64>() * (high / 50.0) / (2.0 * a)
    };
    let falls = |to: f64| {
        let m = out.moments.iter().find(|m| top(m) <= to).unwrap();
        m.time / (a / G).sqrt()
    };
    let ahead: Vec<f64> = TOP.iter().map(|[h, t]| t - falls(*h)).collect();
    println!("the top is ahead {ahead:?}");
    assert!(ahead.iter().all(|t| (-0.05..0.3).contains(t)), "{ahead:?}");
}

/// A tank fills by what comes in, and nothing else.
#[test]
fn a_tank_fills_by_what_comes_in() {
    let size = DVec3::new(0.2, 0.02, 0.2);
    let mesh = box_of([20, 2, 20], size);
    let mut case = water(vec![below(0.02)]);
    let rate = 2e-4;
    case.ends = vec![
        (
            Place::Side(0),
            End::Passes {
                volume: rate,
                liquid: 1.0,
                from: 0.1,
                to: 0.6,
            },
        ),
        (Place::Side(5), End::Open(0.0)),
    ];
    let out = run(&mesh, &case, Runs::default());
    let (first, last) = (&out.samples[0], out.samples.last().unwrap());
    let came = last.liquid - first.liquid;
    assert!((came / (0.5 * rate) - 1.0).abs() < 0.02, "{came}");
    assert!(out.lost < 1e-9, "{}", out.lost);
}

/// A pipe that is open below runs out as a falling column does, and air follows it.
#[test]
fn a_pipe_runs_out_and_air_follows() {
    let mesh = box_of([4, 4, 50], DVec3::new(0.02, 0.02, 0.5));
    let mut case = water(vec![Filled::Inside(crate::Shape::Box {
        low: DVec3::new(-1.0, -1.0, 0.2),
        high: DVec3::new(1.0, 1.0, 0.4),
    })]);
    case.ends = vec![
        (Place::Side(4), End::Open(0.0)),
        (Place::Side(5), End::Open(0.0)),
    ];
    // Its middle falls freely until it reaches the end, from 0.2 m above it.
    let runs = Runs {
        time: 0.18,
        ..Runs::default()
    };
    let out = run(&mesh, &case, runs);
    let last = out.samples.last().unwrap();
    let fallen = out.samples[0].middle.z - last.middle.z;
    // The air it moves counts for one part in 800 of its mass, and more where it is longer.
    assert!(
        (fallen / (0.5 * G * 0.18 * 0.18) - 1.0).abs() < 0.01,
        "{fallen}"
    );
    let long = Runs {
        time: 0.4,
        ..Runs::default()
    };
    let out = run(&mesh, &case, long);
    let last = out.samples.last().unwrap();
    assert!(
        last.liquid < 1e-3 * out.samples[0].liquid,
        "{}",
        last.liquid
    );
    assert!(out.lost < 1e-9, "{}", out.lost);
}
