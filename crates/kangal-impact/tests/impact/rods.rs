// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars and ropes on their way (docs/design/walls-in-a-blow.md, "Bars and
//! ropes").

use crate::parts::{
    balanced, bar as solid_bar, elastic, follow, near, node, DENSITY, SOUND, YOUNG,
};
use kangal_impact::{Bar, BarSection, Body, Ending, Follow, Hold, Meet, NodeRef, Settings, Study};
use std::f64::consts::PI;

const SIDE: f64 = 10.0;
const LONG: f64 = 200.0;

/// A square of 10 in 10 by 10 parts.
fn square() -> BarSection {
    let at = |n: usize| n as f64 - 4.5;
    let parts: Vec<[f64; 3]> = (0..100).map(|n| [at(n % 10), at(n / 10), 1.0]).collect();
    BarSection {
        parts,
        shear: [5.0 / 6.0 * SIDE * SIDE; 2],
        twist: 0.1406 * SIDE.powi(4),
        twist_modulus: 0.208 * SIDE.powi(3),
        radius: 0.5 * SIDE,
    }
}

/// Of the parts: a little less than a twelfth of the fourth power.
fn second() -> f64 {
    square().parts.iter().map(|p| p[2] * p[0] * p[0]).sum()
}

fn line(name: &str, [from, to]: [[f64; 3]; 2], pieces: usize) -> Bar {
    let at = |n: usize| {
        let s = n as f64 / pieces as f64;
        [0, 1, 2].map(|k| from[k] + s * (to[k] - from[k]))
    };
    let points = (0..=pieces).map(at).collect();
    Bar::new(
        name,
        (points, [0.0, 0.0, 1.0]),
        square(),
        elastic(0.3),
        DENSITY,
    )
}

fn quiet(time: f64) -> Settings {
    Settings {
        samples: 400,
        frames: 0,
        ..Settings::until(time)
    }
}

fn clamp(study: &mut Study, body: usize, node: u32) {
    for k in 0..3 {
        let mut direction = [0.0; 3];
        direction[k] = 1.0;
        study.holds.push(Hold {
            body,
            node,
            direction,
            speed: None,
        });
        if let Some(bar) = body.checked_sub(study.bodies.len()) {
            study.bars[bar].still.push((node, direction));
        }
    }
}

/// A bar clamped at one end in its first shape: the frequency, and what each place
/// has at the start for a speed of 1 at the end.
fn first_shape() -> (f64, impl Fn(f64) -> [[f64; 3]; 2]) {
    let root: f64 = 1.875_104_07;
    let along = DENSITY * SIDE * SIDE;
    let rate = (root / LONG).powi(2) * (YOUNG * second() / along).sqrt();
    let part = (root.cosh() + root.cos()) / (root.sinh() + root.sin());
    let own = move |x: f64| {
        let z = root * x / LONG;
        let up = 0.5 * (z.cosh() - z.cos() - part * (z.sinh() - z.sin()));
        let tilt = z.sinh() + z.sin() - part * (z.cosh() - z.cos());
        [[0.0, up, 0.0], [0.0, 0.0, 0.5 * root / LONG * tilt]]
    };
    (rate, own)
}

const SPEED: f64 = 1000.0;

fn started(bar: &mut Bar, shape: &dyn Fn(f64) -> [[f64; 3]; 2]) {
    let own = bar.points.iter().map(|x| shape(x[0]));
    bar.started = own.map(|s| s.map(|v| v.map(|c| SPEED * c))).collect();
}

/// The bar swings as the beam it is: its way and the time of half a swing.
#[track_caller]
fn swings(mut study: Study, end: NodeRef, rate: f64) {
    study.watched.push(end);
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    balanced(&out, 0.005);
    let own: Vec<(f64, f64)> = (out.history.iter())
        .map(|h| (h.time, h.watched[0][0][1]))
        .collect();
    let high = own.iter().map(|h| h.1).fold(f64::MIN, f64::max);
    near(high, SPEED / rate, 0.02);
    let back = own.windows(2).find(|w| w[0].1 > 0.0 && w[1].1 <= 0.0);
    near(back.expect("it comes back")[1].0, PI / rate, 0.02);
}

#[test]
fn a_clamped_bar_swings() {
    let (rate, shape) = first_shape();
    let mut study = Study::new(Vec::new(), quiet(1.1 * PI / rate));
    let mut own = line("bar", [[0.0; 3], [LONG, 0.0, 0.0]], 16);
    started(&mut own, &shape);
    study.bars.push(own);
    clamp(&mut study, 0, 0);
    swings(study, NodeRef { body: 0, node: 16 }, rate);
}

/// Of two pieces that are one at their joint.
#[test]
fn two_bars_that_meet_swing_as_one() {
    let (rate, shape) = first_shape();
    let mut study = Study::new(Vec::new(), quiet(1.1 * PI / rate));
    let half = [0.5 * LONG, 0.0, 0.0];
    for (name, ends) in [
        ("first", [[0.0; 3], half]),
        ("second", [half, [LONG, 0.0, 0.0]]),
    ] {
        let mut own = line(name, ends, 8);
        started(&mut own, &shape);
        study.bars.push(own);
    }
    clamp(&mut study, 0, 0);
    study.meets.push(Meet {
        node: NodeRef { body: 1, node: 0 },
        with: NodeRef { body: 0, node: 8 },
    });
    swings(study, NodeRef { body: 1, node: 8 }, rate);
}

/// It stands on a block that is held all over: as if clamped. What it hands on goes
/// through one triangle of the block.
#[test]
fn a_bar_on_a_held_block_is_clamped() {
    let (rate, shape) = first_shape();
    let block = solid_bar(-20.0, 20.0, 40.0, 1, 2);
    let nodes = block.nodes.len() as u32;
    // The bar begins in the middle of its face, where the four quarters meet.
    let own = [[0.0, 20.0, 20.0], [0.0, 40.0, 20.0], [0.0, 40.0, 40.0]];
    let of = own.map(|at| node(&block, at));
    let block = Body::new("block", block, elastic(0.0), DENSITY);
    let mut study = Study::new(vec![block], quiet(1.1 * PI / rate));
    (0..nodes).for_each(|n| clamp(&mut study, 0, n));
    let mut own = line("bar", [[0.0, 25.0, 22.0], [LONG, 25.0, 22.0]], 16);
    started(&mut own, &shape);
    study.bars.push(own);
    study.follows.push(Follow {
        node: NodeRef { body: 1, node: 0 },
        body: 0,
        of,
        // At 5 along the first side and 2 up.
        shares: [0.75, 0.15, 0.1],
    });
    swings(study, NodeRef { body: 1, node: 16 }, rate);
}

/// An angle of two bars that flies and turns stays as it is and keeps its energy.
#[test]
fn a_corner_flies_and_turns() {
    let time = 2e-3;
    let turn = [0.0, 0.0, 0.5 * PI / time];
    let mut study = Study::new(Vec::new(), quiet(time));
    let corner = [0.0; 3];
    for (name, end) in [("one", [100.0, 0.0, 0.0]), ("two", [0.0, 100.0, 0.0])] {
        let mut own = line(name, [corner, end], 5);
        // About the corner; its middle goes round it, so it flies off as well.
        let at = |x: &[f64; 3]| [[-turn[2] * x[1], turn[2] * x[0], 0.0], turn];
        own.started = own.points.iter().map(at).collect();
        study.bars.push(own);
    }
    study.meets.push(Meet {
        node: NodeRef { body: 1, node: 0 },
        with: NodeRef { body: 0, node: 0 },
    });
    for body in 0..2 {
        for node in [0, 5] {
            study.watched.push(NodeRef { body, node });
        }
    }
    let out = follow(&study);
    balanced(&out, 0.005);
    let (first, last) = (&out.history[0], out.history.last().unwrap());
    let mass = 2.0 * 100.0 * DENSITY * SIDE * SIDE;
    // The middle lies at a quarter of the length along both.
    near(first.momentum[1], mass * turn[2] * 25.0, 1e-6);
    near(first.momentum[0], -mass * turn[2] * 25.0, 1e-6);
    for k in 0..2 {
        near(last.momentum[k], first.momentum[k], 1e-3);
    }
    let start = [corner, [100.0, 0.0, 0.0], corner, [0.0, 100.0, 0.0]];
    let now: Vec<[f64; 3]> = (last.watched.iter().zip(start))
        .map(|(w, x)| [0, 1, 2].map(|k| x[k] + w[0][k]))
        .collect();
    let way = |a: usize, b: usize| [0, 1, 2].map(|k| now[b][k] - now[a][k]);
    // A quarter turn: what pointed along x points along y.
    near(way(0, 1)[1], 100.0, 0.01);
    near(way(2, 3)[0], -100.0, 0.01);
    assert!(way(0, 1)[0].abs() < 2.0, "{now:?}");
    assert!(way(0, 2).iter().all(|d| d.abs() < 1e-6), "{now:?}");
}

/// Thrown off its held end a rope pulls with `sqrt(E rho) v` on its section until
/// the wave is back; thrown towards it, it goes slack and does nothing.
///
/// The front is a jump that the pieces cannot follow, and the steps lose sight of
/// some energy there: a chain of 40 masses reckoned apart by the same rule is off by
/// 0.553 % with steps of 0.9 of the longest and by 0.102 % with half of them.
#[test]
fn a_rope_pulls_and_goes_slack() {
    let speed = 5000.0;
    for sign in [1.0, -1.0] {
        let mut study = Study::new(Vec::new(), quiet(1.5 * LONG / SOUND));
        study.settings.safety = 0.45;
        let mut rope = line("rope", [[0.0; 3], [LONG, 0.0, 0.0]], 40);
        rope.rope = true;
        rope.velocity = [sign * speed, 0.0, 0.0];
        study.bars.push(rope);
        for k in 0..3 {
            let mut direction = [0.0; 3];
            direction[k] = 1.0;
            study.holds.push(Hold {
                body: 0,
                node: 0,
                direction,
                speed: None,
            });
        }
        let out = follow(&study);
        balanced(&out, 0.0015);
        let from = 0.3 * LONG / SOUND;
        let own: Vec<f64> = (out.history.iter())
            .filter(|h| h.time > from)
            .map(|h| h.held[0])
            .collect();
        let pull = own.iter().sum::<f64>() / own.len() as f64;
        let want = (YOUNG * DENSITY).sqrt() * speed * SIDE * SIDE;
        if sign > 0.0 {
            near(-pull, want, 0.03);
        } else {
            assert!(pull.abs() < 1e-3 * want, "{pull}");
        }
    }
}

/// What a bar cannot be is refused.
#[test]
fn bars_that_are_none_are_refused() {
    let refused = |change: &dyn Fn(&mut Study)| {
        let mut study = Study::new(Vec::new(), quiet(1e-4));
        study
            .bars
            .push(line("one", [[0.0; 3], [LONG, 0.0, 0.0]], 4));
        study
            .bars
            .push(line("two", [[0.0; 3], [0.0, LONG, 0.0]], 4));
        change(&mut study);
        let mut watch = kangal_impact::Watch {
            progress: &mut |_| true,
            stopped: &|| false,
        };
        kangal_impact::run(&study, &mut watch).is_err()
    };
    let meet = |a: usize, b: usize| Meet {
        node: NodeRef { body: a, node: 0 },
        with: NodeRef { body: b, node: 0 },
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|s| s.bars[0].density = 0.0));
    assert!(refused(&|s| s.bars[0].up[1] = [1.0, 0.0, 0.0]));
    assert!(refused(&|s| s.bars[1].section.parts.clear()));
    assert!(refused(&|s| s.meets.push(meet(0, 5))));
    assert!(refused(&|s| s.meets.extend([meet(0, 1), meet(1, 0)])));
    assert!(refused(&|s| {
        s.bars[0].rope = true;
        s.meets.push(meet(1, 0));
    }));
}
