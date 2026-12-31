// SPDX-License-Identifier: AGPL-3.0-or-later
//! Step by step through the time.

use super::advect::{advect, Flows};
use super::bend::Bends;
use super::boxes::Boxes;
use super::case::{Runs, TwoFluids};
use super::facets::facets;
use super::levels::Levels;
use super::momentum::{Carrier, Rubs};
use super::pockets::Pockets;
use super::pressure::{Pusher, Pushes};
use super::result::{Moment, TwoFlow};
use super::rims::{rims, Rim};
use super::start::shares;
use super::state::{Room, State};
use super::wet;
use crate::linear::Pattern;
use crate::parallel;
use crate::scheme::Cells;
use crate::{FlowError, Mesh, Place};
use glam::DVec3;

/// A step is at most so many times as long as the one before.
const GROWS: f64 = 1.15;
/// More steps than this no study gets.
const MOST_STEPS: usize = 5_000_000;

/// Told after every step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// s
    pub time: f64,
    pub step: f64,
    pub steps: usize,
    /// m/s
    pub fastest: f64,
}

/// Follows the two fluids of `case` through the cells of `mesh`.
pub fn solve_two(
    mesh: &Mesh,
    case: &TwoFluids,
    runs: &Runs,
    stopped: &dyn Fn() -> bool,
    told: &mut dyn FnMut(&Progress),
) -> Result<TwoFlow, FlowError> {
    case.check(mesh, runs)?;
    let cells = Cells::fluid(mesh);
    let boxes = Boxes::new(mesh);
    let start = shares(&case.start, cells.centre, &boxes);
    let room = Room {
        rims: rims(mesh, case),
        zero: middle(cells.centre),
        boxes,
        cells,
        case,
    };
    let mut s = State::new(&room, start);
    let pairs = room.cells.faces.iter().map(|f| (f.from, f.to));
    let pattern = Pattern::new(room.cells.count(), pairs);
    let tension = case.tension.filter(|t| t.strength > 0.0);
    let mut stepper = Stepper {
        bends: tension.map(|t| (Bends::new(&room, t.angle), t.strength)),
        carrier: Carrier::new(&room, &pattern),
        pusher: Pusher::new(&pattern),
        levels: Levels::new(mesh, case, &room)?,
        pockets: None,
        came: 0.0,
        room: &room,
    };
    stepper.begin(&mut s)?;
    let mut kept = Kept::new(&room, &s, runs);
    let mut step = stepper.longest(&s, runs) * 0.1;
    let mut steps = 0;
    while s.time < runs.time * (1.0 - 1e-12) {
        if stopped() {
            return Err(FlowError::Stopped);
        }
        step = (step * GROWS).min(stepper.longest(&s, runs));
        // The points of the curves are met, and the times at which an inflow begins or ends, or
        // a part of a step more would come in; no tiny step is left before one.
        let turns = room.rims.iter().map(|r| r.turns(s.time) - s.time);
        let to = turns.fold(kept.next(runs) - s.time, f64::min);
        let now = if step >= to {
            to
        } else if 2.0 * step > to {
            0.5 * to
        } else {
            step
        };
        stepper.step(&mut s, now)?;
        steps += 1;
        let fastest = s.fastest();
        if !fastest.is_finite() || steps >= MOST_STEPS || now <= 1e-12 * runs.time {
            return Err(FlowError::Diverged(steps));
        }
        kept.after(&room, &s, runs, now);
        told(&Progress {
            time: s.time,
            step: now,
            steps,
            fastest,
        });
    }
    Ok(kept.done(stepper.came, steps))
}

fn middle(centre: &[DVec3]) -> DVec3 {
    centre.iter().sum::<DVec3>() / centre.len() as f64
}

/// The largest part of a cell that leaves it in a second.
pub(super) fn outflow(room: &Room, s: &State) -> f64 {
    let cells = &room.cells;
    let of = |c: usize| {
        let mut out = 0.0;
        for (f, second) in cells.skin.faces(c) {
            let q = if second { -s.through[f] } else { s.through[f] };
            out += q.max(0.0);
        }
        for k in cells.skin.bounds(c) {
            out += s.out[k].max(0.0);
        }
        out / cells.volume[c]
    };
    (0..cells.count()).map(of).fold(0.0, kangal_field::larger)
}

struct Stepper<'a> {
    room: &'a Room<'a>,
    carrier: Carrier,
    pusher: Pusher,
    /// With the strength of the surface, N/m.
    bends: Option<(Bends, f64)>,
    levels: Levels,
    /// Gas that is shut in, when it gives way.
    pockets: Option<Pockets>,
    /// m³ of liquid that came in, less what left.
    came: f64,
}

/// A step is at most this part of the time in which the stiffest pocket of gas turns by a radian.
const OF_POCKET: f64 = 0.2;

impl Stepper<'_> {
    /// What stands behind the ends and what gas is shut in at the start.
    fn begin(&mut self, s: &mut State) -> Result<(), FlowError> {
        self.levels.stand(self.room, s);
        let law = self.room.case.cushion;
        self.pockets = law.map(|law| Pockets::new(self.room, s, law));
        self.shut_in(s)
    }

    /// Writes the pockets down; refuses what enters where nothing can give way.
    fn shut_in(&self, s: &mut State) -> Result<(), FlowError> {
        let Some(p) = &self.pockets else {
            return Ok(());
        };
        s.shut = p.told();
        let rims = &self.room.rims;
        if !p.is_empty() || rims.iter().any(|r| matches!(r, Rim::Open { .. })) {
            return Ok(());
        }
        let pieces = rims.iter().zip(&self.room.cells.bound);
        let comes = pieces.map(|(r, b)| r.comes(s.time).unwrap_or(0.0) * b.size);
        let (sum, most) = comes.fold((0.0, 0.0), |(s, m): (f64, f64), v| (s + v, m + v.abs()));
        match sum.abs() > 1e-9 * most {
            true => Err(FlowError::Unbalanced(sum)),
            false => Ok(()),
        }
    }

    /// How long a step may be.
    fn longest(&self, s: &State, runs: &Runs) -> f64 {
        let worst = outflow(self.room, s);
        let least = (self.room.cells.volume.iter().copied()).fold(f64::INFINITY, f64::min);
        let size = least.cbrt();
        let mut step = runs.time / runs.samples as f64;
        step = step.min(runs.courant / worst.max(f64::MIN_POSITIVE));
        let pull = self
            .room
            .case
            .pulls
            .at(s.time)
            .length()
            .max(s.pull.length());
        if pull > 0.0 {
            // The shortest wave the cells know swings with the root of the weight over them.
            step = step.min(0.5 * (size / pull).sqrt());
        }
        if let Some(t) = self.room.case.tension.filter(|t| t.strength > 0.0) {
            let both = self.room.case.liquid.density + self.room.case.gas.density;
            let wave = (both * least / (4.0 * std::f64::consts::PI * t.strength)).sqrt();
            step = step.min(0.7 * wave);
        }
        if let Some(p) = &self.pockets {
            step = step.min(OF_POCKET * p.quickest(self.room.case.liquid.density));
        }
        step
    }

    fn step(&mut self, s: &mut State, step: f64) -> Result<(), FlowError> {
        let room = self.room;
        let flows = Flows {
            faces: &s.through,
            bounds: &s.out,
            enters: &s.enters,
        };
        let passed = advect(&room.cells, &room.boxes, &s.share, &s.planes, &flows, step);
        self.came -= passed.bounds.iter().sum::<f64>();
        if let Some(p) = &mut self.pockets {
            p.follow(room, s, &passed, step);
        }
        let density = parallel::collect(s.share.len(), 4, |c| room.density(passed.share[c]));
        let slopes = self.carrier.slopes(room, s);
        let carried = (self.carrier).carried(room, s, &slopes, &passed, &density, step);
        let rubs = Rubs::even(room, &passed.share);
        let velocity = (self.carrier).rubbed(room, &rubs, &slopes, &density, carried, step);
        s.time += step;
        s.pull = room.case.pulls.at(s.time);
        s.planes = room.planes(&passed.share, s.pull);
        s.share = passed.share;
        s.density = density;
        self.levels.stand(room, s);
        self.shut_in(s)?;
        let now: &State = s;
        let grown: Option<Vec<[f64; 2]>> = (self.pockets.as_ref())
            .filter(|p| !p.is_empty())
            .map(|p| parallel::collect(now.share.len(), 10, |c| p.grows(room, now, c, step)));
        let grows = |c: usize, _: f64| grown.as_ref().map_or([0.0; 2], |g| g[c]);
        let tension = (self.bends.as_ref()).map(|(b, strength)| b.pulls(room, s, *strength));
        let by = Pushes {
            velocity: &velocity,
            slopes: &slopes,
            time: s.time,
            step,
            tension: tension.as_deref(),
            grows: match grown {
                Some(_) => Some(&grows),
                None => None,
            },
            straight: true,
        };
        self.pusher.push(room, s, &by)
    }
}

/// What is kept on the way.
struct Kept {
    out: TwoFlow,
    first: f64,
    most: f64,
    /// The largest force on all walls, N.
    largest: f64,
    /// Of the curves.
    points: usize,
}

impl Kept {
    fn new(room: &Room, s: &State, runs: &Runs) -> Kept {
        let n = room.cells.bounds.len();
        let mut kept = Kept {
            out: TwoFlow {
                hardest: vec![f64::NEG_INFINITY; n],
                mean: vec![0.0; n],
                ..TwoFlow::default()
            },
            first: 0.0,
            most: 0.0,
            largest: 0.0,
            points: 0,
        };
        kept.first = volume(room, s);
        kept.most = kept.first;
        kept.point(room, s, runs);
        kept
    }

    /// The time of the next point.
    fn next(&self, runs: &Runs) -> f64 {
        runs.time * self.points as f64 / runs.samples as f64
    }

    fn after(&mut self, room: &Room, s: &State, runs: &Runs, step: f64) {
        for v in &s.share {
            self.out.beyond = (self.out.beyond).max(-v).max(v - 1.0);
        }
        let pressures = wet::pressures(room, s);
        for (k, p) in pressures.iter().enumerate() {
            self.out.hardest[k] = self.out.hardest[k].max(*p);
            self.out.mean[k] += p * step / runs.time;
        }
        if s.time >= self.next(runs) - 1e-9 * runs.time {
            self.point(room, s, runs);
        }
    }

    fn point(&mut self, room: &Room, s: &State, runs: &Runs) {
        let surface = facets(room, s);
        let (pressures, shears) = (wet::pressures(room, s), wet::shears(room, s));
        let sample = wet::sample(room, s, (&pressures, &shears), &surface);
        // Of what the liquid does: the weight of the still gas is no matter.
        let whole = (sample.pushes.iter())
            .filter(|p| matches!(p.place, Place::Wall(_)))
            .map(|p| p.force)
            .sum::<DVec3>();
        self.out.samples.push(sample);
        let moment = |surface| Moment {
            time: s.time,
            share: s.share.iter().map(|v| *v as f32).collect(),
            velocity: s.velocity.iter().map(|v| v.as_vec3().to_array()).collect(),
            inside: wet::inside(room, s).into_iter().map(|v| v as f32).collect(),
            pressure: pressures.iter().map(|v| *v as f32).collect(),
            shear: shears.iter().map(|v| v.as_vec3().to_array()).collect(),
            surface,
        };
        if self.points == 0 || whole.length() > self.largest {
            self.largest = whole.length();
            self.out.strongest = moment(Vec::new());
        }
        let (k, of, last) = (self.points, runs.samples, runs.moments - 1);
        if k == 0 || (k * last) / of > ((k - 1) * last) / of {
            self.out.moments.push(moment(surface));
        }
        self.points += 1;
    }

    fn done(mut self, came: f64, steps: usize) -> TwoFlow {
        let now = self.out.samples.last().map_or(0.0, |s| s.liquid);
        self.most = (self.out.samples.iter()).fold(self.most, |a, s| a.max(s.liquid));
        self.out.lost = match self.most > 0.0 {
            true => (now - self.first - came).abs() / self.most,
            false => 0.0,
        };
        self.out.steps = steps;
        self.out
    }
}

fn volume(room: &Room, s: &State) -> f64 {
    let own = s.share.iter().zip(room.cells.volume);
    own.map(|(a, v)| a * v).sum()
}
