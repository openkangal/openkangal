// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads and supports with a course over the time, rigid bodies, and mass added
//! to small elements.

use crate::parts::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_impact::{
    run, Body, Floor, Hold, Link, LinkEnd, LinkLaw, Load, NodeRef, Settings, Study, Watch,
};
use kangal_response::{Curve, Interpolation};
use std::f64::consts::PI;

fn table(points: Vec<[f64; 2]>) -> Curve {
    Curve::new(points, Interpolation::Linear).unwrap()
}

/// A rigid cube with sides of 10 about the origin.
fn cube() -> Body {
    let side = linspace(-5.0, 5.0, 2);
    Body::new("cube", box_tet4(&side, &side, &side), elastic(0.3), DENSITY)
}

fn rigid(study: &mut Study) {
    study.rigid = vec![0];
    study.watched = vec![NodeRef { body: 0, node: 0 }];
}

/// Holds every node of a body along the axes `on`.
fn guided(study: &mut Study, on: &[usize], speed: Option<usize>) {
    for node in 0..study.bodies[0].mesh.nodes.len() as u32 {
        study.holds.extend(on.iter().map(|&k| {
            let mut direction = [0.0; 3];
            direction[k] = 1.0;
            Hold {
                body: 0,
                node,
                direction,
                speed,
            }
        }));
    }
}

/// A mass on a spring under one half sine that lasts `part` of its period: how
/// much further it goes than under the resting load.
fn magnified(part: f64) -> f64 {
    let (period, force) = (1e-3, 1000.0);
    let mass = DENSITY * 1000.0;
    let stiffness = mass * (2.0 * PI / period).powi(2);
    let lasts = part * period;
    let body = cube();
    let count = body.mesh.nodes.len();
    let mut study = Study::new(vec![body], Settings::until(1.2 * period + lasts));
    study.settings.samples = 4000;
    rigid(&mut study);
    guided(&mut study, &[1, 2], None);
    study.links.push(Link {
        from: LinkEnd {
            body: 0,
            nodes: (0..count as u32).collect(),
        },
        to: None,
        at: [[0.0; 3], [-50.0, 0.0, 0.0]],
        law: LinkLaw::Line {
            stiffness,
            tension: 0.0,
        },
        tension: None,
        breaks: None,
    });
    let sine = |i: u32| {
        let t = f64::from(i) / 200.0;
        [t * lasts, (PI * t).sin().max(0.0)]
    };
    let mut points: Vec<[f64; 2]> = (0..200).map(sine).collect();
    points.push([lasts, 0.0]);
    study.curves.push(table(points));
    let each = force / count as f64;
    study.loads.push(Load::Forces {
        body: 0,
        values: (0..count).flat_map(|_| [each, 0.0, 0.0]).collect(),
        curve: 0,
    });
    let out = follow(&study);
    balanced(&out, 0.01);
    let ways = out.history.iter().map(|h| h.watched[0][0][0].abs());
    ways.fold(0.0, f64::max) * stiffness / force
}

/// Closed form of the pulse on a spring; a load that acts at once and stays
/// would give 2.
#[test]
fn a_half_sine_on_a_mass_and_a_spring() {
    for (part, want) in [
        (0.25, 0.942809),
        (0.51, 1.586093),
        (0.8, 1.768327),
        (2.0001, 1.268034),
    ] {
        near(magnified(part), want, 2e-3);
    }
}

/// A load that begins and ends at once gives a free mass exactly its push.
#[test]
fn a_load_that_jumps_gives_its_push() {
    let body = cube();
    let mass = DENSITY * 1000.0;
    let count = body.mesh.nodes.len();
    let mut study = Study::new(vec![body], Settings::until(1e-3));
    rigid(&mut study);
    guided(&mut study, &[1, 2], None);
    let points = vec![[0.0, 0.0], [2.1e-4, 0.0], [2.1e-4, 1.0], [5.3e-4, 1.0]];
    let points = [points, vec![[5.3e-4, 0.0]]].concat();
    study.curves.push(table(points));
    let each = 100.0 / count as f64;
    study.loads.push(Load::Forces {
        body: 0,
        values: (0..count).flat_map(|_| [each, 0.0, 0.0]).collect(),
        curve: 0,
    });
    let out = follow(&study);
    let last = out.history.last().unwrap();
    near(last.speed[0][0], 100.0 * 3.2e-4 / mass, 1e-9);
    balanced(&out, 1e-6);
}

/// The place is that of the table at every point, bending or not.
#[test]
fn a_support_goes_its_way() {
    for bends in [false, true] {
        let mut study = Study::new(vec![cube()], Settings::until(4e-4));
        rigid(&mut study);
        if bends {
            study.rigid.clear();
        }
        let way = table(vec![[0.0, 0.0], [1.3e-4, 0.5], [2.9e-4, -0.2]]);
        study.curves.push(way.clone());
        study.ways.push(0);
        guided(&mut study, &[0], Some(0));
        guided(&mut study, &[1, 2], None);
        let out = follow(&study);
        for h in &out.history {
            let off = h.watched[0][0][0] - way.at(h.time);
            assert!(off.abs() < 1e-9, "{off} at {}", h.time);
        }
    }
}

#[test]
fn a_support_cannot_be_elsewhere_at_once() {
    let mut study = Study::new(vec![cube()], Settings::until(1e-4));
    let jump = vec![[0.0, 0.0], [5e-5, 0.0], [5e-5, 1.0]];
    study.curves.push(table(jump));
    study.ways.push(0);
    guided(&mut study, &[0], Some(0));
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    assert!(run(&study, &mut watch).is_err());
}

/// A rigid cube thrown flat on a floor without friction comes back as fast.
#[test]
fn a_rigid_body_bounces() {
    let mut body = cube();
    body.velocity = [0.0, 0.0, -1000.0];
    let mut study = Study::new(vec![body], Settings::until(4e-3));
    rigid(&mut study);
    guided(&mut study, &[0, 1], None);
    study.floors.push(Floor {
        point: [0.0, 0.0, -6.0],
        normal: [0.0, 0.0, 1.0],
        friction: 0.0,
    });
    let out = follow(&study);
    near(out.history.last().unwrap().speed[0][2], 1000.0, 0.05);
    assert_eq!(out.largest.0.value, 0.0, "it has no stress");
    balanced(&out, 0.05);
}

/// What is bonded to a rigid body goes with it, and its mass with it.
#[test]
fn a_bar_bonded_to_a_rigid_body_flies_along() {
    let (one, two) = (bar(0.0, 10.0, 4.0, 5, 2), bar(10.0, 10.0, 4.0, 5, 2));
    let faces = [faces(&two, "x0"), faces(&one, "x1")];
    let both = vec![
        Body::new("rigid", one, elastic(0.3), DENSITY).moving([500.0, 0.0, 0.0]),
        Body::new("bar", two, elastic(0.3), DENSITY).moving([500.0, 0.0, 0.0]),
    ];
    let mut study = Study::new(both, Settings::until(1e-4));
    study.rigid = vec![0];
    let [first, second] = faces;
    study.bonds.push(kangal_impact::Bond {
        first: (1, first),
        second: (0, second),
        reach: 0.01,
    });
    let out = follow(&study);
    assert!(out.bonded[0] > 0);
    for v in &out.history.last().unwrap().speed {
        near(v[0], 500.0, 1e-6);
    }
    balanced(&out, 1e-6);
}

/// A bar of elements 1 long, one of them `thin`.
fn with_thin(thin: f64) -> Mesh {
    let mut along = linspace(0.0, 25.0, 25);
    along.extend(linspace(25.0 + thin, 50.0 + thin, 25));
    let side = linspace(0.0, 1.0, 1);
    box_tet4(&along, &side, &side)
}

#[test]
fn mass_is_added_up_to_its_limit() {
    let of = |thin, added| {
        let body = Body::new("bar", with_thin(thin), elastic(0.0), DENSITY);
        let mut study = Study::new(vec![body], Settings::until(2e-5));
        study.settings.added = added;
        study
    };
    let (plain, heavy) = (follow(&of(0.4, 0.0)), follow(&of(0.4, 0.02)));
    assert_eq!(plain.added, [0.0]);
    let got = heavy.added[0];
    assert!(got > 1e-3 && got <= 0.02 + 1e-12, "{got}");
    assert!(heavy.step[1] > 1.1 * plain.step[1], "{:?}", heavy.step);
    // Thinner ones need more than is allowed: the step gets longer by less.
    let less = follow(&of(0.02, 0.02));
    assert!(less.added[0] <= 0.02 + 1e-12 && less.step[1] < heavy.step[1]);
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    assert!(run(&of(0.4, 0.2), &mut watch).is_err());
}
