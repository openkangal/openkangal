// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several models in step: each goes on by itself for a step and hears of the
//! others only at its ends. How they hear of each other decides how much is
//! lost: with values held over the step the error falls as the step, repeated
//! with values that go straight over it as its square.
//!
//! A loop of outputs that hang on inputs at the same moment is not solved: its
//! values are a step old, as the others are.

use crate::PackedError;

/// Something that goes on by a step. Inputs and outputs have numbers of its
/// own.
pub trait Member {
    /// The value of an input over the next step: `value` at its start, and
    /// `slope` a second on, 0 where [`Member::takes_slopes`] is not so.
    fn set(&mut self, input: usize, value: f64, slope: f64) -> Result<(), PackedError>;

    /// An output now. Not asked for between [`Member::set`] and the step.
    fn get(&mut self, output: usize) -> Result<f64, PackedError>;

    /// Goes on from `t` by `h`.
    fn step(&mut self, t: f64, h: f64) -> Result<Went, PackedError>;

    fn takes_slopes(&self) -> bool {
        false
    }

    /// Remembers where it is, for [`Member::go_back`].
    fn keep(&mut self) -> Result<(), PackedError> {
        Err(PackedError::Unfit("it cannot go back a step".into()))
    }

    fn go_back(&mut self) -> Result<(), PackedError> {
        Err(PackedError::Unfit("it cannot go back a step".into()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Went {
    On,
    /// The model wants the run to end.
    Ended,
}

/// An output that is an input of another, by the places of the members.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joint {
    pub from: (usize, usize),
    pub to: (usize, usize),
}

/// How the members hear of each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// All go on from what was so at the start of the step.
    AtOnce,
    /// In their order; each hears already where those before it have come to.
    InTurn,
    /// The step again and again with what came out at its end, until nothing
    /// changes by more than `within`, at most `most` times. All must be able
    /// to go back.
    Repeated { within: f64, most: usize },
}

/// How far a run came.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    pub time: f64,
    pub steps: usize,
    /// A member wanted the end.
    pub ended: bool,
    /// Steps that still changed after the most repeats.
    pub unsettled: usize,
}

/// The steps from `start` to `stop`: all of `step`, the last one shorter
/// where the time is no whole number of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    pub start: f64,
    pub stop: f64,
    pub step: f64,
}

/// More would take more memory for what comes out than there is.
const MOST_STEPS: f64 = 1e7;
/// The part of a step that is only the rounding of its count.
const ROUNDING: f64 = 1e-6;

impl Steps {
    pub fn count(&self) -> Result<usize, PackedError> {
        let unfit = |why: &str| Err(PackedError::Unfit(why.into()));
        let all = [self.start, self.stop, self.step];
        let n = (self.stop - self.start) / self.step;
        if !all.iter().all(|v| v.is_finite()) || self.step <= 0.0 || self.stop <= self.start {
            return unfit("it needs a step above 0 and an end after the start");
        }
        if n > MOST_STEPS {
            return unfit("the step is too small for that time");
        }
        Ok(((n - ROUNDING).ceil() as usize).max(1))
    }

    pub fn is_whole(&self) -> bool {
        let n = (self.stop - self.start) / self.step;
        (n - n.round()).abs() <= ROUNDING
    }

    /// From the count, so that no rounding adds up.
    pub fn at(&self, k: usize, count: usize) -> f64 {
        match k == count {
            true => self.stop,
            false => self.start + k as f64 * self.step,
        }
    }
}

/// Takes all `members` through `steps`. `each` is called at the start and
/// after every step and says whether to go on.
pub fn run(
    members: &mut [&mut dyn Member],
    joints: &[Joint],
    way: Way,
    steps: Steps,
    each: &mut dyn FnMut(f64, &mut [&mut dyn Member]) -> Result<bool, PackedError>,
) -> Result<Told, PackedError> {
    let count = steps.count()?;
    let mut told = Told {
        time: steps.start,
        ..Told::default()
    };
    if !each(steps.start, members)? {
        return Err(PackedError::Stopped);
    }
    for k in 0..count {
        let (t, next) = (steps.at(k, count), steps.at(k + 1, count));
        let h = next - t;
        told.ended = match way {
            Way::AtOnce => {
                let now = read(members, joints)?;
                give(members, joints, &now, &now, h)?;
                all(members, t, h)?
            }
            Way::InTurn => in_turn(members, joints, t, h)?,
            Way::Repeated { within, most } => {
                let (ended, settled) = repeated(members, joints, t, h, within, most)?;
                told.unsettled += usize::from(!settled);
                ended
            }
        };
        told.time = next;
        told.steps = k + 1;
        if !each(next, members)? {
            return Err(PackedError::Stopped);
        }
        if told.ended {
            break;
        }
    }
    Ok(told)
}

fn read(members: &mut [&mut dyn Member], joints: &[Joint]) -> Result<Vec<f64>, PackedError> {
    let one = |j: &Joint| members[j.from.0].get(j.from.1);
    joints.iter().map(one).collect()
}

/// Gives each input the value `from` at the start of the step on its way to
/// `to` at the end. One that takes no slopes gets the middle of them.
fn give(
    members: &mut [&mut dyn Member],
    joints: &[Joint],
    from: &[f64],
    to: &[f64],
    h: f64,
) -> Result<(), PackedError> {
    for ((j, a), b) in joints.iter().zip(from).zip(to) {
        let member = &mut members[j.to.0];
        match member.takes_slopes() {
            true => member.set(j.to.1, *a, (b - a) / h)?,
            false => member.set(j.to.1, 0.5 * (a + b), 0.0)?,
        }
    }
    Ok(())
}

fn all(members: &mut [&mut dyn Member], t: f64, h: f64) -> Result<bool, PackedError> {
    let mut ended = false;
    for m in members.iter_mut() {
        ended |= m.step(t, h)? == Went::Ended;
    }
    Ok(ended)
}

fn in_turn(
    members: &mut [&mut dyn Member],
    joints: &[Joint],
    t: f64,
    h: f64,
) -> Result<bool, PackedError> {
    let mut ended = false;
    for i in 0..members.len() {
        // All are read before the first is set: one can hear of itself.
        let own: Vec<Joint> = joints.iter().filter(|j| j.to.0 == i).copied().collect();
        let now = read(members, &own)?;
        give(members, &own, &now, &now, h)?;
        ended |= members[i].step(t, h)? == Went::Ended;
    }
    Ok(ended)
}

/// Whether one wants the end, and whether the values came to rest.
fn repeated(
    members: &mut [&mut dyn Member],
    joints: &[Joint],
    t: f64,
    h: f64,
    within: f64,
    most: usize,
) -> Result<(bool, bool), PackedError> {
    let start = read(members, joints)?;
    let mut end = start.clone();
    for m in members.iter_mut() {
        m.keep()?;
    }
    let mut round = 1;
    loop {
        give(members, joints, &start, &end, h)?;
        let ended = all(members, t, h)?;
        let now = read(members, joints)?;
        // What is no number is no rest either.
        let settled = now.iter().zip(&end).all(|(a, b)| (a - b).abs() <= within);
        if settled || round >= most {
            return Ok((ended, settled));
        }
        for m in members.iter_mut() {
            m.go_back()?;
        }
        end = now;
        round += 1;
    }
}

#[cfg(test)]
#[path = "together_tests.rs"]
mod tests;
