// SPDX-License-Identifier: AGPL-3.0-or-later
//! The push on a round piston in its bore, where the cells cut the corner between the two in
//! every step in another way.

use super::tests::{attempt, cells, flat_room, fluid, options, Plunger};
use super::{DrawnSweep, MovingFlow, Sweeps};
use crate::walls::{Bore, Joined, Rod};
use crate::{Case, Condition, Entering, Fineness, Place, Walls};
use glam::DVec3;
use std::f64::consts::PI;

const RADIUS: f64 = 0.005;
const HIGH: f64 = 0.04;
const WAY: f64 = 0.015;
const TIME: f64 = 0.1;
const STEPS: usize = 30;

/// The largest difference of the push from the mass of the column times how fast it speeds up,
/// over the largest push, from the first step on.
fn off(size: f64) -> f64 {
    let bore = Rod {
        through: DVec3::ZERO,
        along: DVec3::Z,
        radius: RADIUS,
        face: 0,
    };
    let room = flat_room([-0.006, -0.006, 0.0], [0.006, 0.006, HIGH]);
    let fine = Fineness {
        at_walls: 1,
        ..Fineness::even(size)
    };
    let step = TIME / STEPS as f64;
    let top = |n: usize| {
        let s = n as f64 / STEPS as f64;
        0.02 - WAY * s * s * (3.0 - 2.0 * s)
    };
    let mesh = |n: usize| {
        let walls = Joined(vec![
            Box::new(Bore(bore)) as Box<dyn Walls>,
            Box::new(Plunger {
                radius: RADIUS,
                top: top(n),
            }),
        ]);
        cells(&walls, &room, &fine)
    };
    let open = Condition::Pressure(0.0, Entering::default());
    let case = Case::new(fluid(1e-3)).with(Place::Side(5), open);
    let mut flow = MovingFlow::new(mesh(0), case, options(), step, None).unwrap();
    let area = PI * RADIUS * RADIUS;
    let hand = |n: usize| {
        let s = n as f64 / STEPS as f64;
        1000.0 * area * (HIGH - top(n)) * WAY * (6.0 - 12.0 * s) / (TIME * TIME)
    };
    let largest = (0..=STEPS).map(|n| hand(n).abs()).fold(0.0, f64::max);
    let mut worst = 0.0f64;
    for n in 1..=STEPS {
        let s = n as f64 / STEPS as f64;
        let speed = -WAY * 6.0 * s * (1.0 - s) / TIME;
        let (new, old) = flow.weights();
        let before = old[0] * top(n - 1) + n.checked_sub(2).map_or(0.0, |k| old[1] * top(k));
        // One room, so any of its cells names it.
        let drawn = [DrawnSweep {
            cell: 0,
            by: -speed * area,
            makes: (before - new * top(n)) * area,
        }];
        let moves = |p: Place, _: DVec3| match p {
            Place::Wall(1) => DVec3::Z * speed,
            _ => DVec3::ZERO,
        };
        let f = attempt(&mut flow, &mesh(n), &moves, Sweeps::AsDrawn(&drawn)).unwrap();
        flow.accept();
        let passes = f.openings[0].volume_flow / area;
        assert!((passes + speed).abs() < 1e-3, "{n}: {passes} for {speed}");
        let push = f.force(|p| p == Place::Wall(1), DVec3::ZERO).pressure.z;
        println!("{size} {n}: {push:.5} N for {:.5}", hand(n));
        worst = worst.max((push - hand(n)).abs() / largest);
    }
    println!("{size}: off by {worst:.3}, {:?}", flow.volumes());
    worst
}

/// The friction of the thin layer at the bore, left out here, is 0.05 of the largest push, and
/// the first step, of first order, 0.02 off. Before the sweep was taken as drawn the push was
/// off by more than all of it.
#[test]
fn the_push_on_a_round_piston_follows_its_motion() {
    for size in [0.00125, 0.0009] {
        let worst = off(size);
        assert!(worst < 0.15, "{size}: {worst}");
    }
}
