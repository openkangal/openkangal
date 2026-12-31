// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mechanism whose drives decide every motion: place, speed and forces
//! follow from the time alone.

use crate::acceleration::Answer;
use crate::peaks::Peaks;
use crate::project::{positions, speeds, CONTRADICTION};
use crate::run::Counted;
use crate::state::{Speed, State};
use crate::system::System;
use crate::MotionError;

/// The furthest a body turns from one position looked at to the next, rad.
const TURN: f64 = 0.15;
/// A correction of the turn beyond this is a jump to another way of closing.
const JUMP: f64 = 0.7;
/// How often a step is halved before the mechanism counts as stuck.
const HALVINGS: i32 = 30;

/// The state at `t`, a little after `s`; `None` when it cannot get there.
fn step(sys: &System, s: &State, a: &Answer, from: f64, t: f64) -> Option<State> {
    let h = t - from;
    let mut out = s.clone();
    for ((p, v), a) in (out.places.iter_mut().zip(&s.speeds)).zip(&a.accelerations) {
        let way = h * (v.along + 0.5 * h * a.along);
        let turn = h * (v.turning + 0.5 * h * a.turning);
        if *v != Speed::default() || *a != Speed::default() {
            *p = p.moved(way, turn);
        }
    }
    // The turns are counted from where it probably is.
    sys.count_turns(&mut out);
    let thought = out.places.clone();
    let wanted = |k: usize| -> Vec<f64> {
        let of = sys.equations.iter().map(|e| sys.wanted(e, t)[k]);
        of.collect()
    };
    if !positions(sys, &mut out, &sys.equations, &wanted(0)) {
        return None;
    }
    let jumped =
        (thought.iter().zip(&out.places)).any(|(a, b)| a.turn.angle_between(b.turn) > JUMP);
    if jumped || !speeds(sys, &mut out, &sys.equations, &wanted(1)) {
        return None;
    }
    sys.count_turns(&mut out);
    Some(out)
}

/// Goes from `from` to `to` in small steps, summing the energies.
pub(crate) fn follow(
    sys: &System,
    s: &mut State,
    a: &mut Answer,
    (from, to): (f64, f64),
    sums: &mut [f64; 2],
    (counted, peaks): (&mut Counted, &mut Peaks),
) -> Result<(), MotionError> {
    let mut t = from;
    let least = (to - from) * 0.5f64.powi(HALVINGS);
    let mut h = to - from;
    // Drives that say nothing of what the joints and each other say cannot
    // contradict them: then a contradiction is the end of the way, where the
    // speeds grow without limit.
    let can_fight = a.held.repeats(sys.lasting);
    while t < to {
        let fastest = s.speeds.iter().map(|v| v.turning.length());
        let fastest = fastest.fold(0.0, f64::max);
        // Two steps make a pair for Simpson's rule.
        let mut pair = h.min(to - t);
        if fastest * pair > 2.0 * TURN {
            pair = 2.0 * TURN / fastest;
        }
        // No splinter at the end.
        if t + 1.000_001 * pair >= to {
            pair = to - t;
        }
        let half = t + 0.5 * pair;
        let end = if t + pair >= to { to } else { t + pair };
        let made = step(sys, s, a, t, half).and_then(|mut middle| {
            let m = sys.answer(&middle, half, &a.forces);
            sys.note_meetings(&mut middle, &m.touches);
            let mut last = step(sys, &middle, &m, half, end)?;
            let l = sys.answer(&last, end, &m.forces);
            sys.note_meetings(&mut last, &l.touches);
            let agrees = l.contradiction <= CONTRADICTION;
            (agrees || can_fight).then_some((middle, m, last, l))
        });
        let Some((middle, m, last, l)) = made else {
            counted.rejected += 1;
            h = 0.5 * pair;
            if h < least {
                return Err(MotionError::Stuck(t));
            }
            continue;
        };
        if !(l.contradiction <= CONTRADICTION) {
            return Err(MotionError::Fighting(end));
        }
        let flows = [&*a, &m, &l].map(|a| a.gathered.flow);
        let simpson = |of: fn(&crate::force::Flow) -> f64| {
            (end - t) / 6.0 * (of(&flows[0]) + 4.0 * of(&flows[1]) + of(&flows[2]))
        };
        // Up to the middle by the same parabola.
        let first = |of: fn(&crate::force::Flow) -> f64| {
            (end - t) / 24.0 * (5.0 * of(&flows[0]) + 8.0 * of(&flows[1]) - of(&flows[2]))
        };
        let part = [sums[0] + first(|f| f.given), sums[1] + first(|f| f.lost)];
        peaks.look(sys, &middle, &m, half, part);
        sums[0] += simpson(|f| f.given);
        sums[1] += simpson(|f| f.lost);
        peaks.look(sys, &last, &l, end, *sums);
        counted.steps += 2;
        counted.jammed |= !(m.settled && l.settled);
        t = end;
        h = 2.0 * pair;
        *s = last;
        *a = l;
    }
    Ok(())
}
