// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drop tests.

use crate::parts::{balanced, bar, elastic, flowing, follow, near, DENSITY};
use kangal_impact::{Body, Drop, DropReport, Ending, Floor, Settings, Study};

/// A block falls flat from half a metre: elastic, so it jumps back.
#[test]
fn a_block_falls_flat() {
    let drop = Drop::from(500.0, [0.0, 0.0, -1.0]);
    near(drop.speed(), 3132.1, 1e-4);
    let block = Body::new("block", bar(0.0, 10.0, 20.0, 4, 8), elastic(0.0), DENSITY);
    let study = drop.study(vec![block]).expect("it falls");
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Left);
    let report = DropReport::of(&out);
    near(report.rebound, 1.0, 0.08);
    assert!(report.taken < 1e-9, "{}", report.taken);
    // rho c v on the section of 200 mm², while the wave goes to and fro.
    near(report.force, 40.0 * 3.1321 * 200.0, 0.1);
    let [first, last] = report.contact.expect("it hits");
    near(last - first, 2.0 * 20.0 / 5e6, 0.15);
    balanced(&out, 0.01);
}

/// On its corner it flows there: energy is taken up, the largest stress is at
/// the corner.
#[test]
fn a_soft_block_falls_on_its_corner() {
    let drop = Drop {
        friction: 0.2,
        ..Drop::from(2000.0, [-1.0, -1.0, -1.0])
    };
    let block = Body::new("block", bar(0.0, 10.0, 10.0, 7, 7), flowing(200.0), DENSITY);
    let study = drop.study(vec![block]).expect("it falls");
    let out = follow(&study);
    let report = DropReport::of(&out);
    assert!(report.taken > 0.5 && report.taken < 1.0, "{report:?}");
    assert!(report.stress.value >= 200.0, "{report:?}");
    assert!(report.stress.at.iter().all(|x| *x < 4.0), "{report:?}");
    assert!(report.stress_time > 0.0);
    balanced(&out, 0.02);
}

/// A block slides on a floor and is slowed by `mu g`.
#[test]
fn friction_slows_a_sliding_block() {
    let block = Body::new("block", bar(0.0, 10.0, 10.0, 3, 3), elastic(0.3), DENSITY);
    let mut settings = Settings::until(4e-4);
    settings.frames = 0;
    let mut study = Study::new(vec![block.moving([1000.0, 0.0, 0.0])], settings);
    study.floors.push(Floor {
        point: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        friction: 0.3,
    });
    // Heavy, so little time shows it.
    study.gravity = [0.0, 0.0, -4e6];
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    near(last.speed[0][0], 1000.0 - 0.3 * 4e6 * 4e-4, 0.08);
    let e = &last.energies;
    near(
        e.friction,
        0.5 * 8e-6 * (1e6 - last.speed[0][0].powi(2)),
        0.08,
    );
    balanced(&out, 0.02);
}
