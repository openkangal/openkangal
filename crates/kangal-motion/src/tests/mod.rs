// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whole mechanisms against closed forms and against balances.

mod bends;
mod contacts;
mod driven;
mod free;
mod handed_over;
mod losses;
mod passed_on;
mod refused;
mod rest;

use crate::{run, Along, Body, Drive, How, Joint, JointKind, Law, Model, Outcome, Settings};
use glam::{DMat3, DVec3};

/// mm/s².
const G: f64 = 9810.0;

/// The inertia of a slender bar of `mass` from `a` to `b`, with a little about
/// its own line, about its middle.
fn slender(mass: f64, a: DVec3, b: DVec3) -> DMat3 {
    let l = b - a;
    let across = mass * l.length_squared() / 12.0;
    let u = l.normalize();
    let line = DMat3::from_cols(u * u.x, u * u.y, u * u.z);
    (DMat3::IDENTITY - line) * across + line * (1e-3 * across)
}

fn bar(name: &str, mass: f64, a: DVec3, b: DVec3) -> Body {
    Body::new(name, mass, 0.5 * (a + b), slender(mass, a, b))
}

fn ball(name: &str, mass: f64, radius: f64, at: DVec3) -> Body {
    let own = 0.4 * mass * radius * radius;
    Body::new(name, mass, at, DMat3::from_diagonal(DVec3::splat(own)))
}

fn hinge(name: &str, bodies: [usize; 2], at: DVec3) -> Joint {
    Joint::new(name, JointKind::Revolute, bodies, at, DVec3::Z)
}

fn turns(joint: usize, law: Law) -> Drive {
    Drive {
        name: format!("Drive of {joint}"),
        joint,
        along: Along::Turn,
        how: How::Follows(law),
    }
}

fn go(model: &Model, time: f64, kept: usize) -> Outcome {
    let settings = Settings {
        time,
        kept,
        ..Settings::default()
    };
    let out = run(model, &settings, &mut |_| true).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.ended, None);
    assert!(out.quality.apart < 1e-9, "{:?}", out.quality);
    out
}

/// Every moving body is in balance at every moment.
fn assert_balanced(model: &Model, out: &Outcome) {
    for (i, b) in model.bodies.iter().enumerate().filter(|(_, b)| !b.fixed) {
        for m in 0..out.moments.len() {
            let l = out.loads_on(model, m, i).unwrap();
            assert!(
                l.left.iter().all(|v| *v < 1e-7),
                "{} at {m}: {:?}",
                b.name,
                l.left
            );
        }
    }
}

#[track_caller]
fn assert_near(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() <= within, "{got} is not {want}");
}
