// SPDX-License-Identifier: AGPL-3.0-or-later
//! What changes at events: how relations stand, beats, and what a `when` does.
//! Everything reads the values from before the event; when something changed,
//! it is looked at once more.
//!
//! What is kept, one after the other: the numbers that change at events, how
//! each relation stands, how each condition of a `when` was, the beats that
//! came, and whether the run has begun.

use super::{Model, Seat};
use crate::expr::Look;
use crate::flat::{Act, When};
use crate::EquationError;

/// A beat that comes this part of its time too early is there.
const EARLY: f64 = 1e-6;

fn truth(is: bool) -> f64 {
    f64::from(u8::from(is))
}

impl Model {
    fn places(&self) -> [usize; 5] {
        let own = |w: &When| w.ways.iter().map(|w| w.0.len()).sum::<usize>();
        let conditions: usize = self.flat.whens.iter().map(own).sum();
        let kept = self.flat.kept.len();
        let stands = kept + self.flat.relations.len();
        let beats = stands + conditions;
        let begun = beats + self.flat.beats.len();
        [kept, stands, beats, begun, begun + 1]
    }

    /// How the relations stand.
    pub(super) fn stand<'a>(&self, kept: &'a [f64]) -> &'a [f64] {
        let own = self.flat.kept.len();
        &kept[own..own + self.flat.relations.len()]
    }

    pub(super) fn first_kept(&self) -> Vec<f64> {
        let [_, _, beats, begun, all] = self.places();
        let mut out: Vec<f64> = self.flat.kept.iter().map(|k| k.1).collect();
        out.resize(all, 0.0);
        out[beats..begun].fill(-1.0);
        out
    }

    /// How the relations are at the values of `seat`. One is made only of those before
    /// it, so each is worked out once: one inside the other they would take twice as long
    /// with each more, and the largest of forty numbers for ever.
    fn stands_now(&self, seat: &Seat) -> Vec<f64> {
        let mut own = Vec::with_capacity(self.flat.relations.len());
        for r in &self.flat.relations {
            let now = truth(r.holds(&self.look(seat, Some(&own))));
            own.push(now);
        }
        own
    }

    /// Lets every relation stand as it is at the values of `seat`; true:
    /// something changed.
    pub(super) fn stand_as_now(&self, seat: &mut Seat) -> bool {
        let own = self.stands_now(seat);
        let at = self.flat.kept.len();
        let to = &mut seat.kept[at..at + own.len()];
        let any = *to != own[..];
        to.copy_from_slice(&own);
        any
    }

    fn conditions(&self, l: &Look) -> Vec<f64> {
        let ways = self.flat.whens.iter().flat_map(|w| &w.ways);
        ways.flat_map(|w| &w.0)
            .map(|c| truth(l.at(c) != 0.0))
            .collect()
    }

    /// The conditions as they are at the start do not count as new.
    pub(super) fn remember(&self, seat: &mut Seat) {
        let own = self.conditions(&self.look(seat, Some(self.stand(&seat.kept))));
        let [_, stands, beats, ..] = self.places();
        seat.kept[stands..beats].copy_from_slice(&own);
    }

    /// For each relation a number that falls below 0 where it changes.
    pub fn margins(&self, seat: &Seat, out: &mut Vec<f64>) {
        let stand = self.stand(&seat.kept);
        let l = self.look(seat, Some(stand));
        for (r, s) in self.flat.relations.iter().zip(stand) {
            let own = r.margin(&l);
            out.push(if *s != 0.0 { own } else { -own });
        }
    }

    /// The next beat after `t`.
    pub fn next(&self, t: f64) -> Option<f64> {
        let one = |[first, every]: &[f64; 2]| {
            let n = ((t - first) / every + EARLY).floor() + 1.0;
            first + n.max(0.0) * every
        };
        let all = self.flat.beats.iter().map(one).filter(|n| *n > t);
        all.min_by(f64::total_cmp)
    }

    /// Does what an event asks for at the values of `seat`, which have to be
    /// solved again after it. False: nothing is left to do.
    pub fn switch(&self, seat: &mut Seat) -> Result<bool, EquationError> {
        let [kept, stands, beats, begun, _] = self.places();
        if self.stand_as_now(seat) {
            return Ok(true);
        }
        let mut any = false;
        let mut now = Vec::new();
        for (i, [first, every]) in self.flat.beats.iter().enumerate() {
            let n = ((seat.t - first) / every + EARLY).floor();
            let last = &mut seat.kept[beats + i];
            now.push(n > *last);
            if n > *last {
                *last = n;
                any = true;
            }
        }
        let is_first = seat.kept[begun] == 0.0;
        if is_first {
            seat.kept[begun] = 1.0;
            any = true;
        }
        let was = seat.kept[stands..beats].to_vec();
        let (mut next, mut begins) = (seat.kept[..kept].to_vec(), Vec::new());
        {
            let mut l = self.look(seat, Some(self.stand(&seat.kept)));
            (l.beats, l.is_first) = (&now, is_first);
            let is = self.conditions(&l);
            let mut k = 0;
            for w in &self.flat.whens {
                let mut done = false;
                for (conditions, acts) in &w.ways {
                    let own = k..k + conditions.len();
                    k = own.end;
                    let is_new = own.into_iter().any(|c| is[c] != 0.0 && was[c] == 0.0);
                    if !is_new || done {
                        continue;
                    }
                    (done, any) = (true, true);
                    for a in acts {
                        // What this event set already counts; `pre` does not.
                        let given = next.clone();
                        let l = Look { kept: &given, ..l };
                        match a {
                            Act::Keep(i, e) => next[*i] = l.at(e),
                            Act::Begin(i, e) => begins.push((*i, l.at(e))),
                        }
                    }
                }
            }
        }
        let is_known = next.iter().all(|v| v.is_finite());
        seat.kept[..kept].copy_from_slice(&next);
        for (i, v) in begins {
            let at = self.sorted.states.iter().position(|s| *s == i);
            let Some(at) = at.filter(|_| v.is_finite() && is_known) else {
                let name = &self.flat.unknowns[i].name;
                return EquationError::unsolved(format!(
                    "{name} cannot begin anew at {} s: only what has a derivative can, with a number",
                    seat.t
                ));
            };
            seat.states[at] = v;
        }
        let after = self.conditions(&self.look(seat, Some(self.stand(&seat.kept))));
        any |= after != was;
        seat.kept[stands..beats].copy_from_slice(&after);
        Ok(any)
    }

    /// Refuses where an `assert` of the model does not hold.
    pub fn check(&self, seat: &Seat) -> Result<(), EquationError> {
        let own = self.stands_now(seat);
        let l = self.look(seat, Some(&own));
        match self.flat.held.iter().find(|h| l.at(&h.0) == 0.0) {
            Some((_, why)) => EquationError::unsolved(format!("{why} (at {} s)", seat.t)),
            None => Ok(()),
        }
    }
}
