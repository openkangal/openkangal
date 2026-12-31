// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rates of a slider-crank against its closed formulas (Norton, Design of
//! Machinery, 2012), driven by its crank and by its slider.

use super::Rate;
use crate::joint::{Along, Coordinate, Linked};
use crate::rigid::{rotation, Pose, Relation, Rigid, RigidOptions, V3};
use std::f64::consts::TAU;

const X: V3 = [1.0, 0.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
const CRANK: f64 = 50.0;
const ROD: f64 = 150.0;

/// Where the slider is with the crank at `phi`.
fn place(phi: f64) -> f64 {
    CRANK * phi.cos() + (ROD * ROD - (CRANK * phi.sin()).powi(2)).sqrt()
}

/// Ground, crank, rod and slider with the crank at `phi`; the last relation
/// drives the crank's angle, or the slider's place.
fn slider_crank(phi: f64, by_crank: bool) -> Rigid {
    let mut r = Rigid::new();
    let ground = r.body(Pose::IDENTITY, true);
    let turned = |w: f64, t: V3| Pose {
        rot: rotation([0.0, 0.0, w]),
        t,
    };
    let crank = r.body(turned(phi, [0.0; 3]), false);
    let pin = [CRANK * phi.cos(), CRANK * phi.sin(), 0.0];
    let lean = -(CRANK * phi.sin() / ROD).asin();
    let rod = r.body(turned(lean, pin), false);
    let slider = r.body(turned(0.0, [place(phi), 0.0, 0.0]), false);
    let mut hinge = |a: (usize, V3), b: (usize, V3)| {
        r.relate(Relation::PointPoint { a, b }, 0);
        r.relate(
            Relation::Parallel {
                a: (a.0, Z),
                b: (b.0, Z),
                sign: Some(1.0),
            },
            0,
        );
    };
    hinge((ground, [0.0; 3]), (crank, [0.0; 3]));
    hinge((crank, [CRANK, 0.0, 0.0]), (rod, [0.0; 3]));
    hinge((rod, [ROD, 0.0, 0.0]), (slider, [0.0; 3]));
    r.relate(
        Relation::PointLine {
            a: (slider, [0.0; 3]),
            b: (ground, [0.0; 3], X),
        },
        0,
    );
    r.relate(
        Relation::Parallel {
            a: (slider, X),
            b: (ground, X),
            sign: Some(1.0),
        },
        0,
    );
    let coordinate = |along, axis, body| Coordinate {
        along,
        a: (ground, [0.0; 3]),
        axis,
        b: (body, [0.0; 3]),
        zero: (X, X),
        near: phi,
    };
    let held = if by_crank {
        Linked::held(coordinate(Along::Turn, Z, crank), phi)
    } else {
        Linked::held(coordinate(Along::Slide, X, slider), place(phi))
    };
    r.relate(Relation::Linked(held), 0);
    r
}

fn rates(r: &Rigid, speed: f64) -> Option<Vec<Rate>> {
    r.rates(&[(r.relations.len() - 1, speed)], &RigidOptions::default())
}

#[test]
fn the_slider_goes_as_fast_as_the_formula_says() {
    let mut most = 0.0_f64;
    for k in 0..720 {
        let phi = TAU * f64::from(k) / 720.0;
        let r = slider_crank(phi, true);
        let v = rates(&r, TAU).unwrap()[3];
        let leg = (ROD * ROD - (CRANK * phi.sin()).powi(2)).sqrt();
        let want = -CRANK * TAU * phi.sin() * (1.0 + CRANK * phi.cos() / leg);
        assert!((v.origin[0] - want).abs() < 1e-8, "{v:?} {want} at {phi}");
        assert!(v.origin[1].abs() < 1e-9 && v.turn[2].abs() < 1e-9);
        most = most.max(v.origin[0].abs());
    }
    // One turn a second: 0.331 m/s at the most.
    assert!((most - 331.0).abs() < 0.5, "{most}");
}

#[test]
fn a_slider_at_its_dead_centre_tells_no_rate() {
    assert!(rates(&slider_crank(0.0, false), 10.0).is_none());
    let phi = 1.0;
    let turn = rates(&slider_crank(phi, false), 10.0).unwrap()[1].turn[2];
    let back = rates(&slider_crank(phi, true), turn).unwrap()[3].origin[0];
    assert!((back - 10.0).abs() < 1e-8);
    // A freedom that nothing drives tells none either.
    let mut free = slider_crank(phi, true);
    free.relations.pop();
    assert!(free.rates(&[], &RigidOptions::default()).is_none());
}

#[test]
fn a_body_goes_on_at_its_rate() {
    let r = slider_crank(0.7, true);
    let v = rates(&r, 3.0).unwrap();
    let on = r.moved_on(&v, 0.1);
    let want = slider_crank(1.0, true).bodies[1].pose;
    for (a, b) in on.bodies[1].pose.rot.iter().zip(&want.rot) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12));
    }
    assert!((v[1].at([0.0, 2.0, 0.0])[0] + 6.0).abs() < 1e-9);
}
