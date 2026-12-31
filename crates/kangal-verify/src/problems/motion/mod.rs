// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanisms in motion (docs/design/motion.md). The size of these problems
//! is the error a step in time may make, as a part; their elements are the
//! steps, their nodes the bodies. A mechanism whose drives decide everything
//! has no steps to refine and is computed once.

mod damped_mass;
mod double_pendulum;
mod parallel_four_bar;
mod pendulum;
mod rocker;
mod slider_crank;
mod sliding_block;
mod top;

use crate::{Method, Problem, Run, Status, VerifyError};
use glam::{DMat3, DVec3};
use kangal_motion::{
    run, Along, Body, Drive, How, Joint, JointKind, Law, Model, Outcome, Settings,
};
use kangal_motion::{Moment, StartAt};

/// mm/s².
const GRAVITY: f64 = 9810.0;

pub fn problems() -> Vec<Problem> {
    vec![
        pendulum::problem(),
        double_pendulum::problem(),
        parallel_four_bar::problem(),
        rocker::problem(),
        slider_crank::problem(),
        top::problem(),
        sliding_block::problem(),
        damped_mass::problem(),
    ]
}

/// Of a motion that is integrated.
fn in_time(solve: fn(f64) -> Result<Run, VerifyError>) -> Status {
    Status::Solved(Method {
        sizes: &[1e-6, 1e-8],
        judged_from: 0,
        solve,
    })
}

/// Of one that the drives decide.
fn driven(solve: fn(f64) -> Result<Run, VerifyError>) -> Status {
    Status::Solved(Method {
        sizes: &[1e-8],
        judged_from: 0,
        solve,
    })
}

/// Follows `model` for `time`; `kept` moments after the first.
fn follow(model: &Model, time: f64, kept: usize, size: f64) -> Result<Outcome, VerifyError> {
    let settings = Settings {
        time,
        kept,
        accuracy: size,
        ..Settings::default()
    };
    let say = |e: kangal_motion::MotionError| VerifyError::Engine(e.to_string());
    let out = run(model, &settings, &mut |_| true).map_err(say)?;
    match out.ended.clone() {
        Some(why) => Err(say(why)),
        None => Ok(out),
    }
}

fn last(out: &Outcome) -> &Moment {
    // There is always the one at the start.
    &out.moments[out.moments.len() - 1]
}

fn measured(model: &Model, out: &Outcome, values: Vec<f64>) -> Run {
    Run {
        elements: out.quality.steps,
        nodes: model.bodies.len(),
        values,
    }
}

/// A slender bar from `a` to `b`: no inertia worth naming about its line.
fn bar(name: &str, mass: f64, a: DVec3, b: DVec3) -> Body {
    let l = b - a;
    let across = mass * l.length_squared() / 12.0;
    let u = l.normalize();
    let line = DMat3::from_cols(u * u.x, u * u.y, u * u.z);
    let inertia = (DMat3::IDENTITY - line) * across + line * (1e-3 * across);
    Body::new(name, mass, 0.5 * (a + b), inertia)
}

/// A mass whose own turning does not matter.
fn lump(name: &str, mass: f64, at: DVec3) -> Body {
    Body::new(name, mass, at, DMat3::IDENTITY * (mass * 100.0))
}

/// About z.
fn hinge(name: &str, bodies: [usize; 2], at: DVec3) -> Joint {
    Joint::new(name, JointKind::Revolute, bodies, at, DVec3::Z)
}

/// A drive that turns the first joint evenly.
fn crank(speed: f64) -> Vec<Drive> {
    vec![Drive {
        name: "Crank drive".into(),
        joint: 0,
        along: Along::Turn,
        how: How::Follows(Law::even(0.0, speed)),
    }]
}

fn at_start(joint: usize, along: Along, value: Option<f64>, speed: f64) -> StartAt {
    StartAt {
        joint,
        along,
        value,
        speed: Some(speed),
    }
}

/// The time at which joint 0 last went through 0, close to moment `m`.
fn through_zero(m: &Moment) -> f64 {
    let j = &m.joints[0];
    m.time - j.values[0] / j.speeds[0]
}
