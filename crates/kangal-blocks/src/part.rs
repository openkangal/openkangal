// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the time engine asks of a block.
//!
//! A block has inputs and outputs, which are numbers, and joints, where it
//! meets others both ways: at a joint all have one speed (or temperature) and
//! what they put into it (torque, force, heat) adds up to nothing, or to what
//! the inertia there takes. Between two events a block is smooth; where it is
//! not, it says so by a number that falls below 0 ([`Part::holds`]) and changes
//! its memory there ([`Part::turn`]).

/// What a joint is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    /// rad/s and N m.
    Turning,
    /// m/s and N.
    Sliding,
    /// K and W.
    Warm,
}

/// What a block sees at a moment.
pub struct Now<'a> {
    pub t: f64,
    pub inputs: &'a [f64],
    /// Speeds or temperatures at its joints.
    pub speeds: &'a [f64],
    pub states: &'a [f64],
    pub memory: &'a [f64],
    /// Of a block that holds another: with what.
    pub reaction: f64,
}

/// Inertia, mass or heat capacity at a joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Store {
    pub size: f64,
    /// Speed or temperature at the start.
    pub start: f64,
}

/// What a block may change at an event.
pub struct Turned<'a> {
    pub states: &'a mut [f64],
    pub memory: &'a mut [f64],
    /// At its joints: a blow changes them at once.
    pub speeds: &'a mut [f64],
}

pub trait Part {
    fn inputs(&self) -> usize {
        0
    }

    fn outputs(&self) -> usize {
        0
    }

    fn joints(&self) -> &[Domain] {
        &[]
    }

    /// What changes smoothly in it, as it is at the start.
    fn states(&self) -> Vec<f64> {
        Vec::new()
    }

    /// What changes only at events, as it is at the start.
    fn memory(&self) -> Vec<f64> {
        Vec::new()
    }

    /// Do its outputs hang on its inputs at the same moment? If not,
    /// [`Part::give`] must not read them.
    fn is_direct(&self) -> bool {
        true
    }

    /// Its outputs now.
    fn give(&self, _now: &Now, _out: &mut [f64]) {}

    /// How fast its states change.
    fn slopes(&self, _now: &Now, _out: &mut [f64]) {}

    /// Its states put back where its equations want them, after a step; none:
    /// they stay.
    fn put_back(&self, _now: &Now) -> Result<Option<Vec<f64>>, String> {
        Ok(None)
    }

    fn store(&self, _joint: usize) -> Option<Store> {
        None
    }

    /// The first joint is always so many times as fast as the second.
    fn ratio(&self) -> Option<f64> {
        None
    }

    /// The speed it gives its first joint, whatever that takes.
    fn drives(&self, _now: &Now) -> Option<f64> {
        None
    }

    /// Does it hold its first joint still for ever?
    fn is_ground(&self) -> bool {
        false
    }

    /// What it puts into each of its joints.
    fn through(&self, _now: &Now, _out: &mut [f64]) {}

    /// Can it hold its joints together? It has a `reaction` then, and each of
    /// its joints needs a store or a ground.
    fn reacts(&self) -> bool {
        false
    }

    /// 0 when `now.reaction` is what it should be; `gains` says how fast the
    /// speeds at its joints change.
    fn balance(&self, now: &Now, _gains: &[f64]) -> f64 {
        now.reaction
    }

    /// Numbers that are 0 or more as long as nothing switches; always as
    /// many.
    fn holds(&self, _now: &Now, _out: &mut Vec<f64>) {}

    /// Brings its memory in line with what is so now. Says what happened, an
    /// empty text when that is nothing to tell; none: it stays as it is.
    fn turn(&mut self, _now: &Now, _to: &mut Turned) -> Option<&'static str> {
        None
    }

    /// The next moment after `t` at which something of it breaks off.
    fn next(&self, _t: f64, _memory: &[f64]) -> Option<f64> {
        None
    }

    /// The longest step it can be passed over with.
    fn longest(&self) -> Option<f64> {
        None
    }

    /// Every moment that is kept. Where something may happen it comes twice:
    /// before, and `settled` after all of it.
    fn pass(&mut self, _now: &Now, _settled: bool) -> Result<(), String> {
        Ok(())
    }

    /// Does it want the end?
    fn is_over(&self, _memory: &[f64]) -> bool {
        false
    }

    /// It gives its input so much later, s, and nothing else.
    fn late(&self) -> Option<f64> {
        None
    }

    /// Does its output only change from moment to moment? The gain of a loop
    /// cannot count it.
    fn jumps(&self) -> bool {
        false
    }

    /// Is it the place where a loop is opened to look at its gain?
    fn is_mark(&self) -> bool {
        false
    }
}
