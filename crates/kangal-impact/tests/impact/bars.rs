// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves in bars and bars that meet.

use crate::parts::{balanced, bar, elastic, flowing, follow, near, node, DENSITY, SOUND, YOUNG};
use kangal_field::generate::{box_tet4, linspace};
use kangal_impact::{hand, Body, Ending, Floor, Hold, NodeRef, Settings, Study, Trust};
use kangal_response::Curve;

/// The end of a bar is moved with 1 m/s: a front of stress `rho c v` runs
/// into it.
#[test]
fn a_wave_runs_along_a_bar() {
    let mesh = bar(0.0, 100.0, 5.0, 50, 2);
    let pushed = mesh.node_sets["x0"].clone();
    let watched = node(&mesh, [50.0, 2.5, 2.5]);
    let steel = Body::new("bar", mesh, elastic(0.0), DENSITY);
    // Shortly before the front reaches the other end.
    let mut study = Study::new(vec![steel], Settings::until(1.8e-5));
    study.curves.push(Curve::constant(1000.0));
    study.watched.push(NodeRef {
        body: 0,
        node: watched,
    });
    study.holds.extend(pushed.into_iter().map(|node| Hold {
        body: 0,
        node,
        direction: [1.0, 0.0, 0.0],
        speed: Some(0),
    }));
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    // The middle has half the speed when the front passes.
    let passed = out.history.iter().find(|h| h.watched[0][1][0] > 500.0);
    near(passed.expect("it passes").time, 50.0 / SOUND, 0.03);
    // Behind the front the bar moves with the end under rho c v = 40 MPa.
    let last = &out.history[out.history.len() - 1];
    near(last.watched[0][1][0], 1000.0, 0.03);
    let end = &out.frames[out.frames.len() - 1].bodies[0];
    near(end.stress[watched as usize][0], -40.0, 0.03);
    // The support pushes with stress times section.
    let push = &out.history[out.history.len() / 2].held;
    near(push[0], 40.0 * 25.0, 0.05);
    balanced(&out, 0.01);
}

/// Two equal bars meet and exchange their speeds after 2 L / c.
#[test]
fn two_bars_exchange_their_speeds() {
    let one = Body::new("one", bar(0.0, 40.0, 5.0, 24, 3), elastic(0.0), DENSITY);
    // Other divisions: no node meets a node.
    let two = Body::new("two", bar(40.0, 40.0, 5.0, 24, 2), elastic(0.0), DENSITY);
    let together = hand::bar_contact_time(200_000.0, DENSITY, 40.0);
    let mut settings = Settings::until(2.0 * together);
    settings.samples = 400;
    let study = Study::new(vec![one.moving([2000.0, 0.0, 0.0]), two], settings);
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    near(last.speed[1][0], 2000.0, 0.05);
    assert!(last.speed[0][0].abs() < 100.0, "{:?}", last.speed);
    // Momentum is kept to rounding.
    let start = &out.history[0];
    near(last.momentum[0], start.momentum[0], 1e-9);
    // Half of the time the second has half of the speed.
    let half = out.history.iter().find(|h| h.speed[1][0] > 1000.0);
    near(half.expect("it is hit").time, 0.5 * together, 0.05);
    // rho c v / 2 in the middle of the first, between the front that passes
    // there at L / 2 c and the one that comes back at 3 L / 2 c. At the ends
    // that meet the stress is uneven: their nodes do not match.
    let mid = node(&study.bodies[0].mesh, [20.0, 2.5, 2.5]) as usize;
    let then = |f: &&kangal_impact::Frame| f.time > 0.4 * together;
    let frame = out.frames.iter().find(then).expect("frames are kept");
    near(frame.bodies[0].stress[mid][0], -40.0, 0.05);
    balanced(&out, 0.01);
    let verdict = out.verdict();
    assert_ne!(verdict.trust, Trust::Poor, "{verdict:?}");
}

/// A bar hits a plate that is wider than it, with nodes just beside its edges:
/// those are not below its face, and nothing pushes them sideways.
#[test]
fn a_bar_hits_a_wider_plate() {
    let bar = Body::new("bar", bar(0.0, 10.0, 5.0, 6, 2), elastic(0.3), DENSITY);
    // The nodes lie 0.3 and 0.7 outside of the bar.
    let wide = linspace(-4.3, 9.7, 7);
    let plate = box_tet4(&linspace(10.0, 12.0, 2), &wide, &wide);
    let plate = Body::new("plate", plate, elastic(0.3), DENSITY);
    let bodies = vec![bar.moving([1000.0, 0.0, 0.0]), plate];
    let out = follow(&Study::new(bodies, Settings::until(1e-5)));
    assert_eq!(out.ending, Ending::Complete);
    let [start, last] = [&out.history[0], &out.history[out.history.len() - 1]];
    near(last.momentum[0], start.momentum[0], 1e-9);
    assert!(last.speed[1][0] > 0.0, "{:?}", last.speed);
    balanced(&out, 0.05);
}

/// An elastic bar comes back from a wall with its speed.
#[test]
fn an_elastic_bar_comes_back_from_a_wall() {
    let body = Body::new("bar", bar(0.0, 40.0, 5.0, 24, 2), elastic(0.0), DENSITY);
    let together = hand::bar_contact_time(200_000.0, DENSITY, 40.0);
    let settings = Settings::until(1.5 * together);
    let mut study = Study::new(vec![body.moving([-1000.0, 0.0, 0.0])], settings);
    study.floors.push(Floor {
        point: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
        friction: 0.0,
    });
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    near(last.speed[0][0], 1000.0, 0.05);
    assert_eq!(last.floors[0], [0.0; 3]);
    // The wall gives twice the momentum.
    let each = out.history.windows(2);
    let push: f64 = each
        .map(|h| h[1].floors[0][0] * (h[1].time - h[0].time))
        .sum();
    near(push, last.momentum[0] - out.history[0].momentum[0], 1e-9);
    balanced(&out, 0.01);
}

/// A soft bar flows where it hits the wall and stays shorter.
#[test]
fn a_soft_bar_flows_at_the_wall() {
    let body = Body::new("bar", bar(0.0, 30.0, 6.0, 20, 4), flowing(300.0), DENSITY);
    let mut study = Study::new(
        vec![body.moving([-150_000.0, 0.0, 0.0])],
        // It is off the wall at about 7e-5 s.
        Settings::until(9e-5),
    );
    study.floors.push(Floor {
        point: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
        friction: 0.0,
    });
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    let end = &out.history[out.history.len() - 1].energies;
    // Nearly all the energy flows into plastic work.
    println!("{end:?}");
    assert!(end.plastic > 0.9 * end.start, "{end:?}");
    balanced(&out, 0.03);
    let wanted = hand::bar_shortened(DENSITY, 150_000.0, 300.0);
    let mesh = &study.bodies[0].mesh;
    let free = node(mesh, [30.0, 3.0, 3.0]) as usize;
    let last = &out.frames[out.frames.len() - 1].bodies[0];
    let foot = node(mesh, [0.0, 6.0, 3.0]) as usize;
    let shorter = last.displacement[3 * free] - last.displacement[3 * foot];
    // The formula knows no hardening, so the bar is a little longer.
    near(1.0 + shorter / 30.0, wanted, 0.05);
    // It is thickest at the wall.
    assert!(
        last.displacement[3 * foot + 1] > 0.3,
        "{:?}",
        last.displacement[3 * foot + 1]
    );
}

/// A stretched bar that is let go: when a wave ran through it once it is as
/// much shorter as it was longer.
#[test]
fn a_stretched_bar_is_let_go() {
    const STRAIN: f64 = 1e-3;
    const LENGTH: f64 = 40.0;
    let mesh = bar(0.0, LENGTH, 5.0, 40, 2);
    let stretched = |x: &[f64; 3]| [STRAIN * (x[0] - 0.5 * LENGTH), 0.0, 0.0];
    let start: Vec<f64> = mesh.nodes.iter().flat_map(stretched).collect();
    let end = node(&mesh, [LENGTH, 2.5, 2.5]) as usize;
    let steel = Body {
        displacement: start.clone(),
        ..Body::new("bar", mesh, elastic(0.0), DENSITY)
    };
    let study = Study::new(vec![steel], Settings::until(LENGTH / SOUND));
    let out = follow(&study);
    // E e^2 / 2 times the volume.
    let kept = 0.5 * YOUNG * STRAIN * STRAIN * LENGTH * 25.0;
    near(out.history[0].energies.elastic, kept, 0.005);
    let last = &out.frames[out.frames.len() - 1].bodies[0];
    near(last.displacement[3 * end], -start[3 * end], 0.1);
    balanced(&out, 0.01);
}
