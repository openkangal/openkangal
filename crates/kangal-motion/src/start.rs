// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the position of the model to where the motion starts.

use crate::equation::{Equation, Owner};
use crate::project::{positions, speeds};
use crate::state::State;
use crate::system::System;
use crate::{Along, MotionError};

/// The furthest a joint goes at once: radians, and a part of the size.
const TURN: f64 = 0.1;
const SLIDE: f64 = 0.05;
/// Most steps on the way.
const STEPS: f64 = 100_000.0;

/// The names of the joints that are open in `s`.
fn open(sys: &System, s: &State) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in &sys.equations[..sys.lasting] {
        let by = if e.is_length() { sys.size } else { 1.0 };
        let name = match e.owner {
            Owner::Joint(j) => &sys.model.joints[j].name,
            Owner::Coupling(c) => &sys.model.couplings[c].name,
            Owner::Cam(c) => &sys.model.cams[c].name,
            Owner::Drive(_) | Owner::Start => continue,
        };
        if e.value(s).abs() > 1e-9 * by && !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

/// Where the bodies are at time 0: the drives and the joints told to start
/// somewhere are brought there in small steps, so that a linkage keeps the way
/// it is closed.
pub(crate) fn placed(sys: &System) -> Result<State, MotionError> {
    let mut s = sys.as_told();
    let mut equations = sys.equations.clone();
    let mut wanted: Vec<f64> = equations.iter().map(|e| sys.wanted(e, 0.0)[0]).collect();
    for at in &sys.model.start {
        if let Some(v) = at.value {
            equations.push(asked(sys, at.joint, at.along));
            wanted.push(v - sys.zero(at.joint, at.along));
        }
    }
    let far = |(e, w): (&Equation, &f64)| {
        let step = if e.is_length() {
            SLIDE * sys.size
        } else {
            TURN
        };
        w.abs() / step
    };
    let steps = equations.iter().zip(&wanted).map(far).fold(0.0, f64::max);
    let steps = steps.ceil().clamp(1.0, STEPS) as usize;
    for k in 1..=steps {
        let part = k as f64 / steps as f64;
        let now: Vec<f64> = wanted.iter().map(|w| w * part).collect();
        if !positions(sys, &mut s, &equations, &now) {
            let mut names = open(sys, &s);
            if names.is_empty() {
                names = sys.model.drives.iter().map(|d| d.name.clone()).collect();
            }
            return Err(MotionError::DoesNotClose(names));
        }
        sys.count_turns(&mut s);
    }
    Ok(s)
}

/// The equation of a value asked for at the start.
fn asked(sys: &System, joint: usize, along: Along) -> Equation {
    Equation {
        owner: Owner::Start,
        terms: vec![(1.0, sys.fitted[joint].measure(along))],
    }
}

/// Gives the bodies the speeds they start with where they are.
pub(crate) fn set_going(sys: &System, s: &mut State) -> Result<(), MotionError> {
    let mut equations = sys.equations.clone();
    let mut wanted: Vec<f64> = equations.iter().map(|e| sys.wanted(e, 0.0)[1]).collect();
    for at in &sys.model.start {
        if let Some(v) = at.speed {
            equations.push(asked(sys, at.joint, at.along));
            wanted.push(v);
        }
    }
    if !speeds(sys, s, &equations, &wanted) {
        return Err(MotionError::Fighting(0.0));
    }
    Ok(())
}
