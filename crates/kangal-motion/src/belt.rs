// SPDX-License-Identifier: AGPL-3.0-or-later
//! A belt, rope or chain around wheels (docs/design/motion.md, "Belts"). It
//! is not cut into bodies: each free span is a spring that only pulls, and how
//! much unstretched belt is in it follows from what runs over the wheels at
//! its ends. The belt sticks where it runs on; where one span pulls more than
//! the friction on the wheel holds against the other, it slides so fast that
//! they stay at that limit.

use crate::force::{Applied, By, Gathered};
use crate::state::State;
use crate::system::System;
use crate::{Along, Model, MotionError};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// What grips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    /// The coefficient on the wheel; in a groove that over the sine of half
    /// its angle.
    Friction(f64),
    /// Teeth of the belt: it does not slide.
    Teeth,
    /// Links of this pitch on teeth: the running radius goes up and down
    /// with each. The radii of the wheels are those to the pins.
    Links(f64),
}

/// A wheel under a belt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeltWheel {
    pub body: usize,
    /// The joint it turns in.
    pub joint: usize,
    /// To the line that pulls.
    pub radius: f64,
    /// It stands inside the loop; else it presses on it from outside.
    pub inside: bool,
}

#[derive(Clone, Debug)]
pub struct Belt {
    pub name: String,
    /// In the order the belt runs over them, all axes parallel. Two wheels of
    /// which one is outside: a crossed belt.
    pub wheels: Vec<BeltWheel>,
    /// The force that would make it twice as long.
    pub stiffness: f64,
    /// Force per speed of stretching, for each span.
    pub damping: f64,
    /// What it pulls where the motion starts.
    pub pull: f64,
    /// Mass per length.
    pub mass: f64,
    pub grip: Grip,
}

/// A belt at a moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeltNow {
    /// The pull in the span after each wheel.
    pub pulls: Vec<f64>,
    /// How fast it slides on each wheel: above 0 it runs ahead of it.
    pub slides: Vec<f64>,
}

/// Its wheels as the equations have them.
#[derive(Clone, Debug)]
pub(crate) struct FittedBelt {
    /// The side of its joint each wheel is on.
    sides: Vec<usize>,
    /// Whether each turns with the axis while the belt runs forwards.
    senses: Vec<f64>,
    /// Its first span among all spans of the model.
    pub first: usize,
}

const PARALLEL: f64 = 1e-6;
/// The way to the limit of the friction takes this part of the time a piece
/// of belt needs for a span.
const SOON: f64 = 0.05;
/// At most so long, s: a belt that stands is held too.
const SOONEST: f64 = 1e-3;
/// So many times it is looked which wheels slide.
const ROUNDS: usize = 32;

/// A free span now.
#[derive(Clone, Copy, Debug)]
struct Span {
    /// The way of the belt, and square to it: the wheels inside are there.
    way: DVec3,
    beside: DVec3,
    long: f64,
    longer: f64,
    /// How fast its direction turns about the axis.
    turns: f64,
}

/// A wheel now.
#[derive(Clone, Copy, Debug)]
struct Wheel {
    body: usize,
    centre: DVec3,
    speed: DVec3,
    turning: f64,
}

impl Belt {
    pub(crate) fn check(&self, model: &Model) -> bool {
        let sound = |v: f64| v > 0.0 && v.is_finite();
        let some = |v: f64| v >= 0.0 && v.is_finite();
        let wheel = |w: &BeltWheel| {
            let own = |j: &crate::Joint| j.has(Along::Turn) && j.bodies.contains(&w.body);
            let turns = model.joints.get(w.joint).is_some_and(own);
            let links = match self.grip {
                Grip::Links(pitch) => 2.0 * w.radius > pitch,
                _ => true,
            };
            turns && sound(w.radius) && links
        };
        let grip = match self.grip {
            Grip::Friction(m) | Grip::Links(m) => sound(m),
            Grip::Teeth => true,
        };
        self.wheels.len() >= 2
            && self.wheels.iter().all(wheel)
            && self.wheels.iter().any(|w| w.inside)
            && sound(self.stiffness)
            && [self.damping, self.pull, self.mass].into_iter().all(some)
            && grip
    }

    pub(crate) fn fit(&self, sys: &System, first: usize) -> Result<FittedBelt, MotionError> {
        let bad = |why: &str| Err(MotionError::BadValue(format!("{}: {why}", self.name)));
        let joints: Vec<usize> = self.wheels.iter().map(|w| w.joint).collect();
        let axis = |j: usize| sys.fitted[j].frame[2];
        let z = axis(joints[0]);
        if joints.iter().any(|j| axis(*j).cross(z).length() > PARALLEL) {
            return bad("wheels whose axes are not parallel");
        }
        // Which way round the wheels inside stand.
        let at = |j: usize| sys.model.joints[j].at;
        let inner = self.wheels.iter().filter(|w| w.inside).map(|w| at(w.joint));
        let inner: Vec<DVec3> = inner.collect();
        let around: f64 = (0..inner.len())
            .map(|i| (inner[i] - inner[0]).cross(inner[(i + 1) % inner.len()] - inner[0]))
            .map(|a| a.dot(z))
            .sum();
        let around = if around < 0.0 { -1.0 } else { 1.0 };
        let sense = |w: &BeltWheel| if w.inside { around } else { -around };
        let out = FittedBelt {
            sides: (self.wheels.iter())
                .map(|w| usize::from(sys.fitted[w.joint].bodies[1] == w.body))
                .collect(),
            senses: self.wheels.iter().map(sense).collect(),
            first,
        };
        let s = sys.as_told();
        let wheels = self.now(&out, sys, &s);
        match (0..wheels.len()).all(|i| self.span(&out, sys, &s, &wheels, i).is_some()) {
            true => Ok(out),
            false => bad("wheels that stand in each other"),
        }
    }

    fn axis(&self, sys: &System, s: &State) -> DVec3 {
        let f = &sys.fitted[self.wheels[0].joint];
        s.places[f.bodies[0]].direction(f.frame[2])
    }

    fn now(&self, f: &FittedBelt, sys: &System, s: &State) -> Vec<Wheel> {
        let axis = self.axis(sys, s);
        let of = |(w, side): (&BeltWheel, &usize)| {
            let centre = sys.at(s, w.joint)[*side];
            let speed = &s.speeds[w.body];
            Wheel {
                body: w.body,
                centre,
                speed: speed.at(centre - s.places[w.body].at),
                turning: speed.turning.dot(axis),
            }
        };
        self.wheels.iter().zip(&f.sides).map(of).collect()
    }

    /// The span after wheel `i`; none when its wheels touch.
    fn span(
        &self,
        f: &FittedBelt,
        sys: &System,
        s: &State,
        wheels: &[Wheel],
        i: usize,
    ) -> Option<Span> {
        let axis = self.axis(sys, s);
        let j = (i + 1) % wheels.len();
        let flat = |v: DVec3| v - axis * v.dot(axis);
        let off = flat(wheels[j].centre - wheels[i].centre);
        let parts = flat(wheels[j].speed - wheels[i].speed);
        let [from, to] = [i, j].map(|k| f.senses[k] * self.wheels[k].radius);
        let across = to - from;
        let square = off.length_squared() - across * across;
        if square <= 0.0 {
            return None;
        }
        let long = square.sqrt();
        let way = (long * off - across * axis.cross(off)) / off.length_squared();
        let beside = axis.cross(way);
        let turns = parts.dot(beside) / long;
        Some(Span {
            way,
            beside,
            long,
            longer: parts.dot(way) + across * turns,
            turns,
        })
    }

    /// How much unstretched belt is in each span at the pull it starts with.
    pub(crate) fn lengths(&self, f: &FittedBelt, sys: &System, s: &State) -> Vec<f64> {
        let wheels = self.now(f, sys, s);
        let of = |i: usize| self.span(f, sys, s, &wheels, i).map_or(0.0, |p| p.long);
        let all = (0..wheels.len()).map(of);
        all.map(|l| l / (1.0 + self.pull / self.stiffness))
            .collect()
    }

    /// The running radius of wheel `k` at the end of a span: that of links
    /// falls between two pins.
    fn runs_at(&self, f: &FittedBelt, sys: &System, s: &State, k: usize, span: &Span) -> f64 {
        let radius = self.wheels[k].radius;
        let Grip::Links(pitch) = self.grip else {
            return radius;
        };
        // From the wheel's own mark to where the span touches it.
        let half = (0.5 * pitch / radius).asin();
        let mark = sys.fitted[self.wheels[k].joint].frame[0];
        let mark = s.places[self.wheels[k].body].direction(mark);
        let to = -f.senses[k] * span.beside;
        let axis = self.axis(sys, s);
        let angle = axis.dot(mark.cross(to)).atan2(mark.dot(to));
        radius * (angle.rem_euclid(2.0 * half) - half).cos()
    }

    /// Adds its pulls. Gives how it is and how the lengths in its spans
    /// change.
    pub(crate) fn act(
        &self,
        i: usize,
        (sys, f, s): (&System, &FittedBelt, &State),
        slow: f64,
        out: &mut Gathered,
    ) -> (BeltNow, Vec<f64>) {
        let count = self.wheels.len();
        let kept = &s.ropes[f.first..f.first + count];
        let wheels = self.now(f, sys, s);
        let spans: Option<Vec<Span>> = (0..count)
            .map(|k| self.span(f, sys, s, &wheels, k))
            .collect();
        let Some(spans) = spans.filter(|_| kept.iter().all(|m| *m > 0.0)) else {
            // Wheels in each other: the step that led here is not taken.
            let none = BeltNow {
                pulls: vec![f64::NAN; count],
                slides: vec![0.0; count],
            };
            return (none, vec![f64::NAN; count]);
        };
        let before = |k: usize| (k + count - 1) % count;
        let strain: Vec<f64> = (spans.iter().zip(kept))
            .map(|(p, m)| p.long / m - 1.0)
            .collect();
        // What runs onto each wheel and off it when it sticks, unstretched.
        let radii: Vec<[f64; 2]> = (0..count)
            .map(|k| [before(k), k].map(|p| self.runs_at(f, sys, s, k, &spans[p])))
            .collect();
        let runs: Vec<[f64; 2]> = (0..count)
            .map(|k| {
                let speed = |side: usize, p: usize| {
                    let turning = wheels[k].turning - spans[p].turns;
                    f.senses[k] * radii[k][side] * turning
                };
                let own = [speed(0, before(k)), speed(1, k)];
                // It keeps the stretch with which it ran on.
                let on = if own[0] + own[1] >= 0.0 { before(k) } else { k };
                own.map(|v| v / (1.0 + strain[on].max(0.0)))
            })
            .collect();
        let into = |k: usize| runs[k][1] - runs[(k + 1) % count][0];
        let still: Vec<f64> = (strain.iter())
            .map(|e| self.stiffness * e.max(0.0))
            .collect();
        // What presses on the wheels: without the pull that only turns the
        // belt's own mass around them.
        let fast: Vec<f64> = runs.iter().map(|r| 0.5 * (r[0] + r[1])).collect();
        let presses = |pulls: &[f64], k: usize| {
            let own = self.mass * fast[k] * fast[k];
            [before(k), k].map(|p| (pulls[p] - own).max(0.0))
        };
        let slips = self.slips(
            f,
            slow,
            &spans,
            kept,
            &fast,
            &still,
            &|k| presses(&still, k),
            &into,
        );
        let next = |k: usize| (k + 1) % count;
        let change: Vec<f64> = (0..count)
            .map(|k| into(k) + slips[k] - slips[next(k)])
            .collect();
        let pulls: Vec<f64> = (0..count)
            .map(|k| match strain[k] > 0.0 {
                true => (still[k] + self.damping * (spans[k].longer - change[k])).max(0.0),
                false => 0.0,
            })
            .collect();
        let mut given = 0.0;
        for k in 0..count {
            let (on, off) = (&spans[before(k)], &spans[k]);
            let [pull_on, pull_off] = presses(&pulls, k);
            let w = &wheels[k];
            for (span, force, radius) in [
                (on, -pull_on * on.way, radii[k][0]),
                (off, pull_off * off.way, radii[k][1]),
            ] {
                let arm = -f.senses[k] * radius * span.beside;
                let at = w.centre + arm;
                let speed = &s.speeds[w.body];
                given -= force.dot(speed.at(at - s.places[w.body].at));
                out.applied.push(Applied {
                    by: By::Belt(i),
                    body: w.body,
                    at,
                    force,
                    moment: DVec3::ZERO,
                });
            }
        }
        // What the wheels put in and the spans do not keep is lost.
        for k in (0..count).filter(|k| strain[*k] > 0.0) {
            let (e, m) = (strain[k], kept[k]);
            let faster = spans[k].longer / m - spans[k].long * change[k] / (m * m);
            out.flow.stored += 0.5 * self.stiffness * e * e * m;
            given -= self.stiffness * e * (faster * m + 0.5 * e * change[k]);
        }
        out.flow.lost += given;
        let slides = slips
            .iter()
            .zip(&strain)
            .map(|(v, e)| v * (1.0 + e.max(0.0)));
        let now = BeltNow {
            slides: slides.collect(),
            pulls,
        };
        (now, change)
    }

    /// How much more belt runs over each wheel than sticks to it.
    #[allow(clippy::too_many_arguments)]
    fn slips(
        &self,
        f: &FittedBelt,
        slow: f64,
        spans: &[Span],
        kept: &[f64],
        fast: &[f64],
        pulls: &[f64],
        presses: &dyn Fn(usize) -> [f64; 2],
        into: &dyn Fn(usize) -> f64,
    ) -> Vec<f64> {
        let count = spans.len();
        let mut out = vec![0.0; count];
        let Grip::Friction(friction) = self.grip else {
            return out;
        };
        let (before, next) = (
            |k: usize| (k + count - 1) % count,
            |k: usize| (k + 1) % count,
        );
        // The larger pull less what the smaller one holds.
        let holds = |k: usize| (friction * wrap(&spans[before(k)], &spans[k], f.senses[k])).exp();
        let over = |k: usize| {
            let [on, off] = presses(k);
            match on >= off {
                true => (on - holds(k) * off, before(k), k),
                false => (off - holds(k) * on, k, before(k)),
            }
        };
        let quickest = fast.iter().map(|v| v.abs()).fold(slow, f64::max);
        let shortest = spans.iter().map(|p| p.long).fold(f64::INFINITY, f64::min);
        let soon = (SOON * shortest / quickest).min(SOONEST);
        // The pull of span `p` rises by `[0]` and falls by `[1]` for each
        // length more in it.
        let rises = |p: usize| match pulls[p] > 0.0 {
            true => {
                let by = self.stiffness / kept[p];
                [by * spans[p].longer, by * spans[p].long / kept[p]]
            }
            false => [0.0; 2],
        };
        let mut sliding: Vec<usize> = (0..count).filter(|k| over(*k).0 > 0.0).collect();
        // A belt that slides everywhere runs as it likes: it is held where it
        // slides least.
        if sliding.len() == count {
            let least = (0..count).min_by(|a, b| over(*a).0.total_cmp(&over(*b).0));
            sliding.retain(|k| Some(*k) != least);
        }
        for _ in 0..ROUNDS {
            let n = sliding.len();
            let mut a = vec![0.0; n * n];
            let mut b = vec![0.0; n];
            for (row, k) in sliding.iter().enumerate() {
                let (much, large, small) = over(*k);
                let mut asked = -much / soon;
                for (p, by) in [(large, 1.0), (small, -holds(*k))] {
                    let [own, falls] = rises(p);
                    asked -= by * (own - falls * into(p));
                    for (column, j) in sliding.iter().enumerate() {
                        // What slides on wheel j goes into the span after it
                        // and out of the one before.
                        let goes =
                            f64::from(u8::from(p == *j)) - f64::from(u8::from(next(p) == *j));
                        a[row * n + column] -= by * falls * goes;
                    }
                }
                b[row] = asked;
            }
            let Some(x) = solved(a, b) else {
                break;
            };
            out = vec![0.0; count];
            for (k, x) in sliding.iter().zip(&x) {
                out[*k] = *x;
            }
            // It can only slide towards the larger pull.
            let backwards = |k: &usize| {
                let towards_on = over(*k).1 == before(*k);
                (out[*k] > 0.0) == towards_on && out[*k] != 0.0
            };
            let Some(wrong) = sliding.iter().position(backwards) else {
                break;
            };
            out[sliding[wrong]] = 0.0;
            sliding.remove(wrong);
        }
        out
    }
}

/// The angle a belt goes around a wheel with it.
fn wrap(on: &Span, off: &Span, sense: f64) -> f64 {
    // `beside` is the axis across the way: its turn is that of the way.
    let sin = on.way.cross(off.way).dot(on.way.cross(on.beside));
    let angle = (sense * sin.atan2(on.way.dot(off.way))).rem_euclid(TAU);
    // A straight run past a wheel is no whole turn.
    if angle > TAU - 1e-9 {
        0.0
    } else {
        angle
    }
}

/// The answer of a few equations; none when they do not decide it.
fn solved(mut a: Vec<f64>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        let largest = (i..n).max_by(|p, q| a[p * n + i].abs().total_cmp(&a[q * n + i].abs()))?;
        if a[largest * n + i] == 0.0 {
            return None;
        }
        if largest != i {
            for c in 0..n {
                a.swap(i * n + c, largest * n + c);
            }
            b.swap(i, largest);
        }
        for r in i + 1..n {
            let by = a[r * n + i] / a[i * n + i];
            for c in i..n {
                a[r * n + c] -= by * a[i * n + c];
            }
            b[r] -= by * b[i];
        }
    }
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|c| a[i * n + c] * b[c]).sum();
        b[i] = (b[i] - known) / a[i * n + i];
    }
    b.iter().all(|v| v.is_finite()).then_some(b)
}

/// The radius to the pins of a chain wheel with so many `teeth`.
pub fn chain_radius(pitch: f64, teeth: u32) -> f64 {
    0.5 * pitch / (PI / f64::from(teeth)).sin()
}
