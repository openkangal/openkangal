// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follows a crack from the size that was found until the part breaks.
//!
//! Not the cycles go in steps but the size: each step lets the crack grow by
//! the same part of its size at the place where it grows fastest, and counts
//! the cycles that takes (Runge and Kutta, fourth order). So a million slow
//! cycles and the last hundred cost the same.

use super::law::Law;
use super::slowing::Slowing;
use crate::case::Case;
use crate::crack::Crack;
use crate::diagram::Judged;
use crate::error::CrackError;
use crate::hand;
use std::f64::consts::FRAC_PI_2;

/// The growth of a step as a part of the size.
const STEP: f64 = 0.01;
/// So often the last step is halved to find where the end is.
const HALVES: usize = 40;
const MOST_STEPS: usize = 20_000;

/// Cycles between `most` times the stress of the case and `ratio` times that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub most: f64,
    pub ratio: f64,
    pub cycles: f64,
}

/// What repeats, and for how long it is followed.
#[derive(Clone, Debug, PartialEq)]
pub struct Growing {
    pub law: Law,
    /// One repeat: its blocks one after the other.
    pub blocks: Vec<Block>,
    /// Large cycles slow down the ones after them; without it they are not
    /// taken to, which is on the safe side.
    pub slowing: Option<Slowing>,
    /// Repeats after which it is not followed any more; none: to the end.
    pub until: Option<f64>,
}

impl Growing {
    /// Cycles between the stress of the case and `ratio` times it.
    pub fn steady(law: Law, ratio: f64) -> Growing {
        Growing {
            law,
            blocks: vec![Block {
                most: 1.0,
                ratio,
                cycles: 1.0,
            }],
            slowing: None,
            until: None,
        }
    }

    /// mm in one repeat where the load of the case gives `k`.
    pub(super) fn rate(&self, k: f64) -> f64 {
        if let Some(s) = &self.slowing {
            return s.rate(&self.law, &self.blocks, k);
        }
        let each = |b: &Block| b.cycles * self.law.growth(b.most * k, b.ratio);
        self.blocks.iter().map(each).sum()
    }

    pub(super) fn most(&self) -> f64 {
        self.blocks.iter().map(|b| b.most).fold(0.0, f64::max)
    }

    pub(super) fn check(&self) -> Result<(), CrackError> {
        self.law.check()?;
        let sound = |b: &Block| {
            let fits = b.ratio.is_finite() && b.ratio < 1.0;
            fits && b.most.is_finite() && b.most > 0.0 && b.cycles.is_finite() && b.cycles > 0.0
        };
        let until = self.until.is_none_or(|n| n.is_finite() && n > 0.0);
        if !self.slowing.is_none_or(|s| s.is_usable()) {
            return Err(CrackError::Input("the values of the slowing"));
        }
        if self.blocks.is_empty() || !self.blocks.iter().all(sound) || !until {
            return Err(CrackError::Input("the repeated load"));
        }
        Ok(())
    }
}

/// The crack after so many repeats, under the largest load of a repeat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub repeats: f64,
    pub crack: Crack,
    /// K1 at the deepest point and at the face, MPa·√mm; the same of a
    /// straight crack.
    pub deep: f64,
    pub face: f64,
    pub judged: Judged,
}

/// Why it is not followed any further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The largest load breaks the part.
    Breaks,
    /// No cycle is large enough for this crack.
    Rests,
    /// The repeats asked for are over.
    Lasts,
    /// It is still far from the end after all steps.
    TooLong,
    /// It does not stay in its plane, or turns too sharply to be followed.
    Turns,
}

#[derive(Clone, Debug, PartialEq)]
pub struct History {
    /// By rising repeats; the first is the crack that was found.
    pub moments: Vec<Moment>,
    pub end: End,
    /// The repeats after which it was through the wall.
    pub through: Option<f64>,
    /// From these repeats on a single one lets it grow by more than a step:
    /// the order of the loads inside one is then smeared over it.
    pub coarse: Option<f64>,
}

impl History {
    /// The repeats until it breaks; none: it does not.
    pub fn life(&self) -> Option<f64> {
        let last = self.moments.last()?;
        (self.end == End::Breaks).then_some(last.repeats)
    }

    /// The last crack that still holds.
    pub fn last(&self) -> Option<&Moment> {
        self.moments.last()
    }
}

/// Follows the crack of `case`.
pub fn grow(case: &Case, growing: &Growing) -> Result<History, CrackError> {
    growing.check()?;
    case.check()?;
    let most = growing.most();
    let mut at = (0.0, case.crack);
    let mut out = History {
        moments: vec![moment(case, most, at)?],
        end: End::TooLong,
        through: None,
        coarse: None,
    };
    if !out.moments[0].judged.holds() {
        out.end = End::Breaks;
        return Ok(out);
    }
    for _ in 0..MOST_STEPS {
        let Some(mut next) = stepped(case, growing, at, STEP) else {
            out.end = End::Rests;
            return Ok(out);
        };
        if out.coarse.is_none() && next.0 - at.0 < 1.0 {
            out.coarse = Some(at.0);
        }
        let lost = (next.0 + next.1.depth + next.1.length).is_nan();
        if lost || matches!(moment(case, most, next), Err(CrackError::NoNumber)) {
            return Err(CrackError::NoNumber);
        }
        let past = |s: (f64, Crack)| past(case, growing, most, s);
        let mut ended = past(next);
        if ended.is_some() {
            let (mut low, mut high) = (0.0, STEP);
            for _ in 0..HALVES {
                let middle = 0.5 * (low + high);
                let there = stepped(case, growing, at, middle);
                match there.is_none_or(|s| past(s).is_some()) {
                    true => high = middle,
                    false => low = middle,
                }
            }
            // Of several things inside the step the first one counts.
            ended = stepped(case, growing, at, high).and_then(past).or(ended);
            next = stepped(case, growing, at, low).unwrap_or(at);
        }
        at = next;
        match ended {
            Some(Past::Wall) => {
                out.through = Some(at.0);
                at.1 = through(case, &at.1);
                let now = case.with(at.1);
                if now.check().is_err() || !moment(&now, most, at)?.judged.holds() {
                    out.moments.push(moment(case, most, next)?);
                    out.end = End::Breaks;
                    return Ok(out);
                }
            }
            Some(Past::End) => out.end = End::Lasts,
            Some(Past::Line) => out.end = End::Breaks,
            None => {}
        }
        out.moments.push(moment(case, most, at)?);
        if matches!(ended, Some(Past::End | Past::Line)) {
            return Ok(out);
        }
    }
    Ok(out)
}

/// What a step ran past.
enum Past {
    /// The load it can carry, or the width of the wall.
    Line,
    Wall,
    End,
}

fn past(case: &Case, growing: &Growing, most: f64, s: (f64, Crack)) -> Option<Past> {
    let (repeats, crack) = s;
    if growing.until.is_some_and(|n| repeats >= n) {
        return Some(Past::End);
    }
    let reach = case.wall.reach(crack.shape);
    if crack.shape.is_curved() && crack.depth >= reach {
        return Some(Past::Wall);
    }
    let holds = moment(case, most, s).is_ok_and(|m| m.judged.holds());
    (!holds).then_some(Past::Line)
}

/// The straight crack one that is through the wall goes on as.
fn through(case: &Case, crack: &Crack) -> Crack {
    Crack {
        shape: crack.shape.through(),
        depth: case.wall.thickness,
        ..*crack
    }
}

fn moment(case: &Case, most: f64, (repeats, crack): (f64, Crack)) -> Result<Moment, CrackError> {
    let now = case.with(crack);
    now.check()?;
    let [face, deep] = ends(&now);
    let judged = now.judge(most);
    if judged.safety.is_nan() {
        return Err(CrackError::NoNumber);
    }
    Ok(Moment {
        repeats,
        crack,
        deep: most * deep,
        face: most * face,
        judged,
    })
}

/// K1 at the face and at the deepest point.
fn ends(case: &Case) -> [f64; 2] {
    let s = case.stress.on_crack(&case.crack, &case.wall);
    [0.0, FRAC_PI_2].map(|angle| hand::of_split(&case.crack, &case.wall, s, angle))
}

/// How depth and length grow in one repeat, mm.
fn rates(case: &Case, growing: &Growing) -> [f64; 2] {
    let [face, deep] = ends(case).map(|k| growing.rate(k));
    match case.crack.shape.is_curved() {
        true => [deep, face],
        false => [0.0, deep],
    }
}

/// The crack grown by the part `step` of its size where it grows fastest,
/// and the repeats after it; none when it does not grow.
fn stepped(
    case: &Case,
    growing: &Growing,
    (repeats, crack): (f64, Crack),
    step: f64,
) -> Option<(f64, Crack)> {
    // The change of depth, length and repeats with the part grown.
    let change = |by: [f64; 2]| {
        let mut now = case.with(Crack {
            depth: crack.depth + by[0],
            length: crack.length + by[1],
            ..crack
        });
        // Within a step it may run a little past the wall or the width.
        let reach = now.wall.reach(crack.shape);
        now.crack.depth = now.crack.depth.min(reach);
        let room = now.wall.room(crack.shape);
        now.crack.length = now.crack.length.min(room * (1.0 - 1e-9));
        let [depth, length] = rates(&now, growing);
        // A straight crack has no depth, and none that grows.
        let of = |rate: f64, size: f64| if rate == 0.0 { 0.0 } else { rate / size };
        let share =
            kangal_field::largest([of(depth, now.crack.depth), of(length, now.crack.length)]);
        if share.is_nan() {
            return Some([share; 3]);
        }
        if !(share > 0.0) {
            return None;
        }
        if share.is_infinite() {
            let part = |rate: f64, size: f64| if rate.is_infinite() { size } else { 0.0 };
            let c = now.crack;
            return Some([part(depth, c.depth), part(length, c.length), 0.0]);
        }
        Some([depth / share, length / share, 1.0 / share])
    };
    let by = |k: [f64; 3], h: f64| [k[0] * h, k[1] * h];
    let k1 = change([0.0; 2])?;
    let k2 = change(by(k1, 0.5 * step)).unwrap_or(k1);
    let k3 = change(by(k2, 0.5 * step)).unwrap_or(k2);
    let k4 = change(by(k3, step)).unwrap_or(k3);
    let sum = |i: usize| step / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    let grown = Crack {
        depth: crack.depth + sum(0),
        length: crack.length + sum(1),
        ..crack
    };
    Some((repeats + sum(2), grown))
}
