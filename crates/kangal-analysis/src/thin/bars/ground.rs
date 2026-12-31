// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars in the ground: what the soil beside them answers when they move sideways
//! and along (docs/design/frame-case.md, "In the ground").
//!
//! The answer sideways of clay follows a curve. The state is found in rounds: the
//! slope of the curves takes their place, the bars are solved, and the step is
//! shortened while the forces off balance do not fall along it. A curve never
//! falls, so there is one state, and the rounds go down to it.

use super::places::Line;
use super::{BarPart, BarShape};
use crate::thin::in_words;
use crate::AnalysisError;
use glam::{DMat3, DVec3};
use kangal_shell::{Load as Own, Model, Place, Rail, Rest, ShellError, Spring};

/// What the soil answers per length of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Soil {
    /// Straight: force per length and way, N/mm².
    Even(f64),
    /// Clay by its strength without draining.
    Clay {
        /// In water, or stiff clay above the water: another shape of the curve.
        soft: bool,
        /// MPa at the surface, and how much more with each mm of depth.
        strength: f64,
        growth: f64,
        /// The strain at half the strength; none: by the strength.
        strain: Option<f64>,
        /// Of the soil, less that of water it stands in, N/mm³.
        weight: f64,
        /// 0.5 in soft clay, 0.25 in firm clay.
        firm: f64,
    },
}

/// Ground around a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Which of the bars.
    pub bar: usize,
    /// Of length 1, out of the ground, and how far along it the surface is, mm.
    pub up: DVec3,
    pub level: f64,
    pub soil: Soil,
    /// What holds it along itself, force per length and way, N/mm².
    pub grip: f64,
}

/// The most that is held against a bar goes from 3 to 9 times strength and width.
const AT_TOP: f64 = 3.0;
const DEEP: f64 = 9.0;
/// Below this part of the way at half the strength the curve is straight.
const START: f64 = 0.01;
/// A slope is never less than this part of the first one.
const LEAST: f64 = 1e-6;
/// A beam over the length in which an even bed takes the bending up.
const PIECE: f64 = 0.1;
const ROUNDS: usize = 40;
/// Forces off balance over the largest load.
const ENOUGH: f64 = 1e-6;
/// Halvings of the search for the loads the ground still holds.
const SEARCHED: usize = 8;

/// The strain at half the strength, by the strength in MPa.
fn usual_strain(strength: f64) -> f64 {
    let between = |from: f64, to: f64, [a, b]: [f64; 2]| {
        a + (b - a) * ((1e3 * strength - from) / (to - from)).clamp(0.0, 1.0)
    };
    match 1e3 * strength {
        c if c < 50.0 => 0.020,
        c if c < 100.0 => between(50.0, 100.0, [0.010, 0.007]),
        c if c < 200.0 => between(100.0, 200.0, [0.007, 0.005]),
        _ => 0.004,
    }
}

/// The curve of the soil at one depth: force per length over the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Curve {
    Even(f64),
    Clay {
        /// N/mm.
        most: f64,
        /// The way at half of it, mm.
        half: f64,
        power: f64,
        /// It is all of it from so many times that way on.
        full: f64,
    },
}

impl Curve {
    /// `depth` and `width` in mm.
    pub(super) fn at(soil: &Soil, depth: f64, width: f64) -> Curve {
        match *soil {
            Soil::Even(k) => Curve::Even(k),
            Soil::Clay {
                soft,
                strength,
                growth,
                strain,
                weight,
                firm,
            } => {
                let c = strength + growth * depth;
                let times = AT_TOP + weight * depth / c + firm * depth / width;
                let strain = strain.unwrap_or_else(|| usual_strain(c));
                let (power, full) = if soft { (1.0 / 3.0, 8.0) } else { (0.25, 16.0) };
                Curve::Clay {
                    most: times.min(DEEP) * c * width,
                    half: 2.5 * strain * width,
                    power,
                    full,
                }
            }
        }
    }

    /// The force for a way of `y` ≥ 0 and its slope.
    pub(super) fn force(&self, y: f64) -> [f64; 2] {
        match *self {
            Curve::Even(k) => [k * y, k],
            Curve::Clay {
                most,
                half,
                power,
                full,
            } => {
                let part = y / half;
                if part < START {
                    let slope = 0.5 * most * START.powf(power - 1.0) / half;
                    [slope * y, slope]
                } else if part < full {
                    let own = 0.5 * most * part.powf(power);
                    [own, power * own / y]
                } else {
                    [most, 0.0]
                }
            }
        }
    }

    fn first_slope(&self) -> f64 {
        self.force(0.0)[1]
    }

    fn most(&self) -> Option<f64> {
        match *self {
            Curve::Even(_) => None,
            Curve::Clay { most, .. } => Some(most),
        }
    }
}

/// A point of the model with the soil beside half of both its beams.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct InGround {
    pub bar: usize,
    point: u32,
    along: DVec3,
    /// mm of the bar.
    length: f64,
    curve: Curve,
}

/// What the ground does to a bar in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundResult {
    pub bar: usize,
    /// The largest way sideways, mm, and push of the soil, N/mm.
    pub way: f64,
    pub push: f64,
    /// The largest part of what the soil can hold that is used; none: a bed
    /// without an end.
    pub used: Option<f64>,
}

/// The longest beams the soil beside `shape` asks for, mm.
pub(super) fn finest(shape: &BarShape, young: f64, ground: &Ground) -> f64 {
    let width = shape.width();
    let slope = match Curve::at(&ground.soil, 10.0 * width, width) {
        Curve::Even(k) => k,
        // Where it matters the bar has gone a good part of the way at half the
        // strength: the line to there.
        Curve::Clay { most, half, .. } => 0.5 * most / (0.25 * half),
    };
    let [a, b] = shape.section.second;
    let bends = 4.0 * young * a.min(b);
    PIECE * (bends / slope.max(f64::MIN_POSITIVE)).powf(0.25)
}

pub(super) fn check(ground: &Ground) -> Result<(), &'static str> {
    let good = |v: f64| v >= 0.0 && v.is_finite();
    let soil = match ground.soil {
        Soil::Even(k) => good(k),
        Soil::Clay {
            strength,
            growth,
            strain,
            weight,
            firm,
            ..
        } => {
            strength > 0.0
                && [strength, growth, weight, firm].into_iter().all(good)
                && strain.is_none_or(|e| e > 0.0 && e.is_finite())
        }
    };
    if !soil || !good(ground.grip) {
        return Err("a value of the ground is not usable");
    }
    Ok(())
}

/// Puts the ground beside a bar: what follows a curve into `out`, the rest as
/// springs. Soil hinders a bar from turning about itself too; that is taken as held
/// at one point under the surface that no joint (`joined`, 0 to 1) is at.
pub(super) fn beside(
    line: &Line,
    part: &BarPart,
    (ground, joined): (&Ground, &[f64]),
    model: &mut Model,
    out: &mut Vec<InGround>,
) -> Result<(), &'static str> {
    let points: Vec<DVec3> = line.points().collect();
    let depth = |x: DVec3| ground.level - x.dot(ground.up);
    let width = part.shape.width();
    let mut below = vec![(0.0, DVec3::ZERO); points.len()];
    for (k, ends) in points.windows(2).enumerate() {
        let [a, b] = [depth(ends[0]), depth(ends[1])];
        // The part of the beam that is under the surface.
        let share = match (a > 0.0, b > 0.0) {
            (true, true) => 1.0,
            (false, false) => continue,
            (true, false) => a / (a - b),
            (false, true) => b / (b - a),
        };
        let way = ends[1] - ends[0];
        for own in &mut below[k..k + 2] {
            own.0 += 0.5 * share * way.length();
            own.1 += way.normalize();
        }
    }
    let mut under = Vec::new();
    for (n, ((length, along), x)) in below.into_iter().zip(&points).enumerate() {
        if length <= 0.0 {
            continue;
        }
        let along = along.normalize();
        let point = line.first + n as u32;
        let is_joined = joined.iter().any(|t| (t - line.at[n]).abs() < 1e-4);
        under.push((point, along, n > 0 && n + 1 < points.len() && !is_joined));
        let mut spring = |stiffness: DMat3| {
            model.springs.push(Spring {
                of: vec![(point, 1.0)],
                arm: DVec3::ZERO,
                stiffness: stiffness * length,
            });
        };
        let [on, across] = split(along);
        if ground.grip > 0.0 {
            spring(on * ground.grip);
        }
        match Curve::at(&ground.soil, depth(*x).max(0.0), width) {
            Curve::Even(k) => {
                if k > 0.0 {
                    spring(across * k);
                }
            }
            curve => out.push(InGround {
                bar: ground.bar,
                point,
                along,
                length,
                curve,
            }),
        }
    }
    if under.is_empty() {
        return Err(
            "no part of it is below the surface of the ground: check its height and direction",
        );
    }
    let middle = under.len() / 2;
    let own = under.iter().enumerate().filter(|(_, own)| own.2);
    if let Some((_, (point, along, _))) = own.min_by_key(|(k, _)| k.abs_diff(middle)) {
        model.rails.push(Rail {
            place: Place::Point(*point),
            turn: true,
            direction: *along,
            value: 0.0,
        });
    }
    Ok(())
}

fn outer(a: DVec3) -> DMat3 {
    DMat3::from_cols(a * a.x, a * a.y, a * a.z)
}

/// The part along a direction and the part across it.
fn split(along: DVec3) -> [DMat3; 2] {
    let on = outer(along);
    [on, DMat3::IDENTITY - on]
}

impl InGround {
    /// The push of the bar on the soil per length for a way across it, and how it
    /// grows with that.
    fn answer(&self, y: DVec3) -> (DVec3, DMat3) {
        let across = split(self.along)[1];
        let least = LEAST * self.curve.first_slope();
        let size = y.length();
        let [force, slope] = self.curve.force(size);
        if size == 0.0 {
            return (DVec3::ZERO, across * slope);
        }
        let to = y / size;
        let chord = force / size;
        let own = outer(to);
        let grows = (across - own) * chord.max(least) + own * slope.max(least);
        (to * force, grows)
    }

    fn way(&self, rest: &Rest) -> Result<DVec3, AnalysisError> {
        let [moved, _] = rest.at(Place::Point(self.point)).map_err(in_words)?;
        Ok(split(self.along)[1] * moved)
    }
}

/// A state of the ground: the way of each point, and the push of the bar on it that
/// everything else is in balance with.
struct State {
    ways: Vec<DVec3>,
    pushes: Vec<DVec3>,
}

/// Bars with soil that follows a curve.
pub(super) struct Bedded<'a> {
    pub model: &'a Model,
    pub loads: &'a [Own],
    pub ground: &'a [InGround],
    pub stopped: &'a dyn Fn() -> bool,
}

/// The state at rest, with the model it was solved with and the loads that stand for
/// the curves in it.
pub(super) struct Settled {
    pub model: Model,
    pub rest: Rest,
    /// The sum of those loads.
    pub extra: DVec3,
}

impl Bedded<'_> {
    /// Under the loads times `share`; none: it finds no rest.
    fn settle(&self, share: f64) -> Result<Option<Settled>, AnalysisError> {
        let count = self.ground.len();
        let loads: Vec<Own> = self.loads.iter().map(|l| times(l, share)).collect();
        let largest = loads.iter().map(size_of).fold(0.0, kangal_field::larger);
        let mut now: Option<State> = None;
        for _ in 0..ROUNDS {
            if (self.stopped)() {
                return Err(AnalysisError::Stopped);
            }
            let zero = vec![DVec3::ZERO; count];
            let ways = now.as_ref().map_or(&zero, |s| &s.ways);
            let mut model = self.model.clone();
            let mut all = loads.clone();
            let mut extra = DVec3::ZERO;
            let mut slopes = Vec::with_capacity(count);
            for (own, y) in self.ground.iter().zip(ways) {
                let (push, grows) = own.answer(*y);
                model.springs.push(Spring {
                    of: vec![(own.point, 1.0)],
                    arm: DVec3::ZERO,
                    stiffness: grows * own.length,
                });
                let force = (grows * *y - push) * own.length;
                extra += force;
                all.push(Own::Force {
                    place: Place::Point(own.point),
                    force,
                    moment: DVec3::ZERO,
                });
                slopes.push((push, grows));
            }
            let mut found = match model.rest(&[all], self.stopped) {
                // Held as long as nothing moved: the soil has given way since.
                Err(ShellError::NotHeld) if now.is_some() => return Ok(None),
                found => found.map_err(in_words)?,
            };
            let rest = found.remove(0);
            let mut next = State {
                ways: Vec::with_capacity(count),
                pushes: Vec::with_capacity(count),
            };
            for ((own, y), (push, grows)) in self.ground.iter().zip(ways).zip(&slopes) {
                let to = own.way(&rest)?;
                next.pushes.push(*push + *grows * (to - *y));
                next.ways.push(to);
            }
            if !next.ways.iter().all(|y| y.is_finite()) {
                return Ok(None);
            }
            let step = match &now {
                None => 1.0,
                Some(from) => self.shortened(from, &next),
            };
            // Loads by the length and heat show in what reaches the soil.
            let own = self.ground.iter().zip(&next.pushes);
            let reaches = own.map(|(g, q)| q.length() * g.length);
            let size = reaches.fold(largest, kangal_field::larger);
            if step == 1.0 && self.off_balance(&next) <= ENOUGH * size {
                return Ok(Some(Settled { model, rest, extra }));
            }
            if let Some(from) = &now {
                let mix = |a: &[DVec3], b: &mut [DVec3]| {
                    b.iter_mut().zip(a).for_each(|(b, a)| *b = a.lerp(*b, step));
                };
                mix(&from.ways, &mut next.ways);
                mix(&from.pushes, &mut next.pushes);
            }
            now = Some(next);
        }
        Ok(None)
    }

    /// The largest force between the bars and the soil that is not in balance, N.
    fn off_balance(&self, s: &State) -> f64 {
        let own = self.ground.iter().zip(&s.ways).zip(&s.pushes);
        kangal_field::largest(own.map(|((g, y), q)| (*q - g.answer(*y).0).length() * g.length))
    }

    /// The part of the way from one state to the next along which the forces off
    /// balance fall.
    fn shortened(&self, from: &State, to: &State) -> f64 {
        let along = |a: f64| -> f64 {
            let all = (0..self.ground.len()).map(|k| {
                let d = to.ways[k] - from.ways[k];
                let y = from.ways[k] + d * a;
                let q = from.pushes[k].lerp(to.pushes[k], a);
                let own = &self.ground[k];
                d.dot(q - own.answer(y).0) * own.length
            });
            all.sum()
        };
        let first = along(0.0).abs();
        let mut a = 1.0;
        while a > 1e-4 && along(a).abs() > 0.8 * first {
            a *= 0.5;
        }
        a
    }

    pub(super) fn rest(&self) -> Result<Settled, AnalysisError> {
        if let Some(found) = self.settle(1.0)? {
            return Ok(found);
        }
        let (mut holds, mut fails) = (0.0, 1.0);
        for _ in 0..SEARCHED {
            let middle = 0.5 * (holds + fails);
            match self.settle(middle)? {
                Some(_) => holds = middle,
                None => fails = middle,
            }
        }
        Err(AnalysisError::Condition(format!(
            "the ground gives way: it holds {:.0} % of the loads, not all of them",
            100.0 * holds
        )))
    }

    pub(super) fn results(&self, settled: &Settled) -> Result<Vec<GroundResult>, AnalysisError> {
        let mut out: Vec<GroundResult> = Vec::new();
        for own in self.ground {
            let y = own.way(&settled.rest)?.length();
            let push = own.curve.force(y)[0];
            let at = match out.iter().position(|r| r.bar == own.bar) {
                Some(at) => at,
                None => {
                    out.push(GroundResult {
                        bar: own.bar,
                        ..GroundResult::default()
                    });
                    out.len() - 1
                }
            };
            let r = &mut out[at];
            r.way = kangal_field::larger(r.way, y);
            r.push = kangal_field::larger(r.push, push);
            if let Some(most) = own.curve.most() {
                r.used = Some(kangal_field::larger(r.used.unwrap_or(0.0), push / most));
            }
        }
        Ok(out)
    }
}

/// The largest force a load puts on one point, about; N.
fn size_of(load: &Own) -> f64 {
    match load {
        Own::Force { force, moment, .. } => force.length().max(1e-3 * moment.length()),
        _ => 0.0,
    }
}

fn times(load: &Own, by: f64) -> Own {
    match load.clone() {
        Own::Force {
            place,
            force,
            moment,
        } => Own::Force {
            place,
            force: force * by,
            moment: moment * by,
        },
        Own::OnBeam { beam, force } => Own::OnBeam {
            beam,
            force: force * by,
        },
        Own::Free(share) => Own::Free(share * by),
        // Bars get no others.
        other => other,
    }
}

#[cfg(test)]
#[path = "ground_tests.rs"]
mod tests;
