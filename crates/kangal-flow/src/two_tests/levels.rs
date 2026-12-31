// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ends with a level behind them, and the waves that pass them.

use super::*;
use crate::two::{Level, Wave};

fn level(height: f64, swallows: bool, wave: Option<Wave>) -> End {
    End::Level(Level {
        pressure: 0.0,
        up: DVec3::Z,
        height,
        swallows,
        wave,
    })
}

/// A channel with water of `deep` m and open air above.
fn channel(count: [usize; 2], size: [f64; 2], start: Filled, ends: [End; 2]) -> (Mesh, TwoFluids) {
    let [long, high] = size;
    let mesh = box_of([count[0], 1, count[1]], DVec3::new(long, 0.05, high));
    let mut case = water(vec![start]);
    case.ends = vec![
        (Place::Side(0), ends[0]),
        (Place::Side(1), ends[1]),
        (Place::Side(5), End::Open(0.0)),
    ];
    (mesh, case)
}

#[test]
fn water_between_two_equal_levels_stays_still() {
    for swallows in [false, true] {
        // Between two rows of cells, and at the edge of one.
        for deep in [0.113, 0.1] {
            let ends = [level(deep, swallows, None); 2];
            let (mesh, case) = channel([20, 10], [0.4, 0.2], below(deep), ends);
            let runs = Runs {
                time: 0.5,
                ..Runs::default()
            };
            let last = run(&mesh, &case, runs).samples.pop().unwrap();
            assert!(last.fastest < 1e-3, "{deep} {swallows}: {}", last.fastest);
            let liquid = last.liquid / (0.4 * 0.05 * deep);
            assert!((liquid - 1.0).abs() < 1e-4, "{liquid}");
        }
    }
}

/// A long hump in the middle parts into two that run out: hardly anything of it is left.
#[test]
fn a_hump_leaves_through_ends_that_swallow_it() {
    let (long, deep) = (2.0, 0.1);
    let left = || {
        let ends = [level(deep, true, None); 2];
        // A block of water a little higher than the rest.
        let hump = Filled::Inside(crate::Shape::Box {
            low: DVec3::new(0.8, -1.0, -1.0),
            high: DVec3::new(1.2, 1.0, 1.1 * deep),
        });
        let (mesh, mut case) = channel([80, 16], [long, 0.2], below(deep), ends);
        case.start.push(hump);
        // Four times the way from the middle to an end: short waves are slower.
        let runs = Runs {
            time: 2.0 * long / (G * deep).sqrt(),
            ..Runs::default()
        };
        let out = run(&mesh, &case, runs);
        // Of the highest column of cells: a few drops that stay on the water are no wave.
        let height = |m: &crate::two::Moment| {
            let mut all = vec![-deep; 80];
            for (c, share) in m.share.iter().enumerate().take(mesh.fluid) {
                all[(mesh.centre[c].x / long * 80.0) as usize] += f64::from(*share) * 0.2 / 16.0;
            }
            kangal_field::largest(all)
        };
        let last = out.samples.last().unwrap();
        (
            height(out.moments.last().unwrap()) / height(&out.moments[0]),
            last.liquid - long * 0.05 * deep,
            out.samples[0].liquid - long * 0.05 * deep,
        )
    };
    let (height, more, first) = left();
    assert!(height < 0.2, "{height}");
    assert!(more.abs() < 0.15 * first, "{more} of {first}");
}

/// A wave let in at one end and swallowed at the other: as high as it was asked for, at the
/// speed of the theory of small waves.
#[test]
fn a_wave_comes_in_and_runs_through() {
    let (deep, high, period) = (0.2, 0.01, 1.0);
    let wave = Wave {
        height: high,
        period,
    };
    let k = crate::two::wave_number(2.0 * std::f64::consts::PI / period, deep, G);
    let length = 2.0 * std::f64::consts::PI / k;
    let long = 1.5 * length;
    let ends = [level(deep, true, Some(wave)), level(deep, true, None)];
    let (mesh, case) = channel([60, 30], [long, 0.3], below(deep), ends);
    let runs = Runs {
        time: 6.0 * period,
        moments: 121,
        samples: 600,
        ..Runs::default()
    };
    let out = run(&mesh, &case, runs);
    // The height of the water over the time in two columns a quarter of a wave apart.
    let rows = |x: usize| -> Vec<f64> {
        let height = |m: &crate::two::Moment| -> f64 {
            let own = (0..mesh.fluid).filter(|c| {
                let at = mesh.centre[*c].x / long * 60.0;
                at as usize == x
            });
            own.map(|c| f64::from(m.share[c]) * 0.01).sum::<f64>() - deep
        };
        out.moments.iter().map(height).collect()
    };
    // The last three swings.
    let last = |v: &[f64]| v[60..].to_vec();
    let [one, two] = [20, 30].map(|x| last(&rows(x)));
    let size = kangal_field::largest(one.iter().map(|v| v.abs()));
    assert!((size / high - 1.0).abs() < 0.2, "{size}");
    // By the parts that go with the sine and the cosine of the period.
    let turned = |v: &[f64]| -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (i, y) in v.iter().enumerate() {
            let turn = 2.0 * std::f64::consts::PI * i as f64 / 20.0;
            s += y * turn.sin();
            c += y * turn.cos();
        }
        s.atan2(c)
    };
    let mut later = turned(&two) - turned(&one);
    if later < 0.0 {
        later += 2.0 * std::f64::consts::PI;
    }
    // Ten columns of a fortieth of a wave each.
    let told = 0.5 * std::f64::consts::PI;
    assert!((later / told - 1.0).abs() < 0.12, "{later} {told}");
}

/// A level without a weight across it cannot be.
#[test]
fn a_level_needs_a_weight() {
    let (mesh, mut case) = channel(
        [4, 4],
        [0.1, 0.1],
        below(0.05),
        [level(0.05, true, None); 2],
    );
    case.pulls.weight = DVec3::NEG_X * G;
    let refused = solve_two(&mesh, &case, &Runs::default(), &|| false, &mut |_| ()).unwrap_err();
    assert!(matches!(refused, crate::FlowError::BadInput(_)));
}
