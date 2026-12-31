// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wheel that breaks in two inside a ring.

use crate::parts::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_impact::{Body, Link, LinkEnd, LinkLaw, Outcome, Settings, Spin, Study};
use std::f64::consts::{FRAC_PI_2, PI};

/// 10 000 turns a minute.
const TURNING: f64 = 1e4 * PI / 30.0;
const THICK: f64 = 4.0;
/// Bore and outside, and cells along the half of them.
const WHEEL: [f64; 2] = [5.0, 20.0];
const PIECES: usize = 8;

/// A piece of a tube about z: radii and angles from and to, and the cells
/// along r, around and along z. Its sets are those of the box it is bent from.
fn arc(radii: [f64; 2], angles: [f64; 2], cells: [usize; 3]) -> Mesh {
    let mut mesh = box_tet4(
        &linspace(radii[0], radii[1], cells[0]),
        &linspace(angles[0], angles[1], cells[1]),
        &linspace(0.0, THICK, cells[2]),
    );
    for x in &mut mesh.nodes {
        *x = [x[0] * x[1].cos(), x[0] * x[1].sin(), x[2]];
    }
    mesh
}

/// The halves of a wheel, the one towards -x on a bearing, in a ring that is
/// held below.
fn broken(until: f64, threads: usize) -> Outcome {
    let half = |name, from: f64| {
        let mesh = arc(WHEEL, [from, from + PI], [3, PIECES, 1]);
        let mut body = Body::new(name, mesh, flowing(350.0), DENSITY);
        body.spin = Some(Spin {
            point: [0.0; 3],
            speed: [0.0, 0.0, TURNING],
        });
        body
    };
    // The seam is on the side that nothing hits.
    let ring = arc([22.0, 24.0], [-0.98 * PI, 0.98 * PI], [1, 32, 1]);
    let bodies = vec![
        half("left", FRAC_PI_2),
        half("piece", -FRAC_PI_2),
        Body::new("ring", ring, flowing(350.0), DENSITY),
    ];
    let mut settings = Settings::until(until);
    settings.threads = Some(threads);
    let mut study = Study::new(bodies, settings);
    assert!(study.hold_set(2, "z0", [true; 3]));
    study.links.push(Link {
        from: LinkEnd {
            body: 0,
            nodes: study.bodies[0].mesh.node_sets["x0"].clone(),
        },
        to: None,
        // On the axis, not in the middle of the half bore.
        at: [[0.0, 0.0, 0.5 * THICK]; 2],
        law: LinkLaw::Point {
            axes: [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            stiffness: [0.0, 1e5, 1e5, 0.0, 0.0, 0.0],
        },
        tension: None,
        breaks: None,
    });
    follow(&study)
}

/// The bearing gets the lost balance at once, so twice `m r w²` at most; the
/// piece goes straight on and turns on, and is off the axis by the gap of 2 mm
/// after 0.65 ms. The ring stops it by yielding, and no energy comes or goes:
/// contacts that began at their full depth beside an edge made 1.7 % here.
#[test]
fn half_a_wheel_flies_into_its_ring() {
    let out = broken(8e-4, 1);
    balanced(&out, 0.003);
    let first = &out.history[0];
    let corners = 0.5 * PIECES as f64 * (PI / PIECES as f64).sin();
    let mass = DENSITY * THICK * corners * (WHEEL[1].powi(2) - WHEEL[0].powi(2));
    // m r w²: its speed at the start is r w.
    let pull = mass * first.speed[1][1] * TURNING;
    near(first.momentum[1].abs() + 1.0, 1.0, 1e-9);
    let most = out.links[0].across;
    told("times m r w²", most / pull, 2.0);
    assert!(most > 1.7 * pull && most < 2.3 * pull, "{most} for {pull}");
    let moves = |h: &&kangal_impact::HistoryPoint| h.speed[2].iter().any(|v| *v != 0.0);
    let hit = out.history.iter().find(moves).unwrap().time;
    near(hit, 6.5e-4, 0.03);
    let last = &out.history[out.history.len() - 1];
    let turning = first.energies.kinetic;
    told("taken by the ring", last.plastic[2], 0.0);
    assert!(last.plastic[2] > 0.0 && last.plastic[2] < 0.5 * turning);
    assert!(last.speed[1][0] < 0.0, "it goes back: {:?}", last.speed[1]);
}

/// The same numbers to the last digit for any number of threads.
#[test]
fn threads_do_not_change_the_numbers() {
    let one = broken(2e-5, 1);
    for threads in [2, 5] {
        let other = broken(2e-5, threads);
        assert_eq!(one.history, other.history);
        assert_eq!(one.frames, other.frames);
    }
}
