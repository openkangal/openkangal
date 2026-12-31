// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bringing the bodies back to where and to how their joints let them be,
//! with the least motion, weighed by their masses.

use crate::equation::Equation;
use crate::state::State;
use crate::system::System;

/// Lengths as a part of the size of the mechanism, and angles.
const CLOSED: f64 = 1e-12;
/// Good enough when it gets no better.
const NEARLY: f64 = 1e-9;
const TRIES: usize = 30;
/// The furthest a body turns in one correction, radians.
const TURN: f64 = 0.4;
/// Contradictions up to this part of what is asked for are rounding.
pub(crate) const CONTRADICTION: f64 = 1e-6;
/// Speeds this small, 1/s, are nothing.
const STILL: f64 = 1e-9;

/// How far `equations` are from `wanted`: the largest, lengths as a part of
/// the size.
pub(crate) fn apart(sys: &System, s: &State, equations: &[Equation], wanted: &[f64]) -> f64 {
    let off: Vec<f64> = (equations.iter().zip(wanted))
        .map(|(e, w)| e.value(s) - w)
        .collect();
    sys.largest(equations, &off)
}

/// Moves the bodies until `equations` have the values `wanted`; false, with
/// the bodies anywhere, when they cannot.
pub(crate) fn positions(
    sys: &System,
    s: &mut State,
    equations: &[Equation],
    wanted: &[f64],
) -> bool {
    let mut before = f64::INFINITY;
    for _ in 0..TRIES {
        let now = apart(sys, s, equations, wanted);
        if now <= CLOSED || (now <= NEARLY && now >= 0.5 * before) {
            return true;
        }
        if !now.is_finite() {
            return false;
        }
        before = now;
        let held = sys.hold(s, equations);
        let off: Vec<f64> = (equations.iter().zip(wanted))
            .map(|(e, w)| w - e.value(s))
            .collect();
        let step = held.motion(&held.forces(&off));
        let turn = step
            .bodies
            .iter()
            .map(|m| m.turning.length())
            .fold(0.0, f64::max);
        let by = if turn > TURN { TURN / turn } else { 1.0 };
        for (p, m) in s.places.iter_mut().zip(&step.bodies) {
            if *m != crate::Speed::default() {
                *p = p.moved(by * m.along, by * m.turning);
            }
        }
        for (y, m) in s.bent.iter_mut().zip(&step.bent) {
            *y += by * m;
        }
        sys.carry(s);
    }
    apart(sys, s, equations, wanted) <= NEARLY
}

/// Changes the speeds until the left sides of `equations` change at the
/// speeds `wanted`; false when these contradict each other.
pub(crate) fn speeds(sys: &System, s: &mut State, equations: &[Equation], wanted: &[f64]) -> bool {
    let held = sys.hold(s, equations);
    let now = held.times(&s.speeds);
    let off: Vec<f64> = wanted.iter().zip(&now).map(|(w, n)| w - n).collect();
    let more = held.motion(&held.forces(&off));
    for (v, m) in s.speeds.iter_mut().zip(&more.bodies) {
        v.along += m.along;
        v.turning += m.turning;
    }
    for (z, m) in s.bending.iter_mut().zip(&more.bent) {
        *z += m;
    }
    sys.carry(s);
    let left: Vec<f64> = (wanted.iter().zip(held.times(&s.speeds)))
        .map(|(w, n)| w - n)
        .collect();
    let size = |b: &[f64]| sys.largest(equations, b);
    size(&left) <= CONTRADICTION * size(wanted).max(size(&now)) + STILL
}
