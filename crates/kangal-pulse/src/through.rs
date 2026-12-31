// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plane wave that goes straight at a wall of bodies which repeats sideways as in
//! mirrors: what comes back and what gets through, over a band from one pulse. Metal
//! stands where the electric field ends on, mirrors for the magnetic one stand on the
//! other two sides; the empty room between them carries a plane wave as it is.

use crate::{Grid, Pulse, PulseError, Room, Side, Stretch, Stuff, LIGHT, Z0};
use std::f64::consts::TAU;

/// Steps between two looks at what is left in the room.
const LOOK: usize = 64;
/// The run ends when so much of the largest strength is left.
const LEFT: f64 = 1e-8;

/// The wall between open ends.
pub struct Case<'a> {
    pub grid: &'a Grid,
    /// The first one is empty space; it fills the room before and behind the bodies.
    pub stuffs: &'a [Stuff],
    /// The wave goes up along this axis, its electric field stands along the other.
    pub axis: usize,
    pub field: usize,
    /// The planes along `axis`.
    pub on: &'a Stretch,
    /// Hz: what the pulse is made for.
    pub band: [f64; 2],
    /// Hz: where the answer is told.
    pub at: &'a [f64],
    /// Hz: of the fields at `near`.
    pub shown: f64,
    /// Points, mm, at which the electric field is wanted.
    pub near: &'a [[f64; 3]],
    /// s: no longer than this.
    pub longest: f64,
}

/// At one frequency, over the wave that comes in, real and imaginary part; both at the
/// face of the bodies they leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Hz.
    pub frequency: f64,
    pub back: [f64; 2],
    pub through: [f64; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Through {
    pub points: Vec<Point>,
    /// The electric field along X, Y and Z at each point asked for, over that of the wave
    /// at the face of the bodies, real and imaginary part.
    pub near: Vec<[[f64; 2]; 3]>,
    /// Each step: time, s; what comes in at the face; what comes back and gets through
    /// where they are read. Over the largest that comes in.
    pub over_time: Vec<[f64; 4]>,
    /// The part of the strength left in the room at the end.
    pub left: f64,
    /// Hz: how what is left swings, when the time ran out first.
    pub rings: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct Complex([f64; 2]);

impl Complex {
    fn times(self, o: Complex) -> Complex {
        let ([a, b], [c, d]) = (self.0, o.0);
        Complex([a * c - b * d, a * d + b * c])
    }

    fn over(self, o: Complex) -> Complex {
        let [c, d] = o.0;
        let size = c * c + d * d;
        let Complex([a, b]) = self.times(Complex([c, -d]));
        Complex([a / size, b / size])
    }

    /// Its turn alone.
    fn turn(self) -> Complex {
        let size = self.0[0].hypot(self.0[1]);
        Complex(self.0.map(|v| v / size))
    }

    fn less(self, o: Complex) -> Complex {
        Complex([self.0[0] - o.0[0], self.0[1] - o.0[1]])
    }

    fn add(&mut self, value: f64, [cos, sin]: [f64; 2]) {
        self.0[0] += value * cos;
        self.0[1] -= value * sin;
    }
}

/// Running sums at one frequency.
#[derive(Clone, Copy, Default)]
struct Sums {
    /// With the bodies.
    before: Complex,
    after: Complex,
    /// Without them.
    alone: [Complex; 4],
}

impl Case<'_> {
    fn check(&self) -> Result<(), PulseError> {
        let refuse = |what: &str| Err(PulseError::BadValue(what.into()));
        let good = |v: f64| v > 0.0 && v.is_finite();
        if self.axis > 2 || self.field > 2 || self.axis == self.field {
            return refuse("the way of the wave and of its field");
        }
        let band = good(self.band[0]) && good(self.band[1]) && self.band[0] <= self.band[1];
        if !(band && good(self.shown) && self.at.iter().all(|f| good(*f))) {
            return refuse("the range of frequencies");
        }
        if !good(self.longest) {
            return refuse("the longest time");
        }
        if self.on.lines != self.grid.lines[self.axis] {
            return refuse("the planes along the way of the wave");
        }
        match self.stuffs.first() {
            Some(Stuff::Wave(w)) if *w == crate::Wave::EMPTY => Ok(()),
            _ => refuse("the material before the bodies"),
        }
    }

    /// Of the walls around: open along the way, metal where the field ends.
    fn sides(&self) -> [[Side; 2]; 3] {
        [0, 1, 2].map(|a| match a {
            _ if a == self.axis => [Side::Open; 2],
            _ if a == self.field => [Side::Metal; 2],
            _ => [Side::Mirror; 2],
        })
    }

    /// The same way without bodies, one brick wide.
    fn alone(&self, dt: f64) -> Result<Room, PulseError> {
        let widest = |a: usize| {
            let own = self.grid.lines[a].windows(2).map(|w| w[1] - w[0]);
            own.fold(0.0, kangal_field::larger)
        };
        let lines = [0, 1, 2].map(|a| match a == self.axis {
            true => self.on.lines.clone(),
            false => vec![0.0, widest(a)],
        });
        let grid = Grid {
            of: vec![0; self.on.lines.len() - 1],
            lines,
        };
        Room::with_step(&grid, &self.stuffs[..1], self.sides(), dt)
    }

    /// Starts the wave with the value `value` of the pulse, everywhere across the way.
    fn drive(&self, room: &mut Room, bricks: [usize; 3], value: f64) {
        let lines = &self.on.lines;
        let i = self.on.source;
        // A sheet of current `2 / Z0` sends 1 V/mm to each side.
        let current = 2.0 * value / Z0 * 2.0 / (lines[i + 1] - lines[i - 1]);
        let other = 3 - self.axis - self.field;
        for j in 0..bricks[self.field] {
            for k in 0..=bricks[other] {
                let mut at = [0; 3];
                (at[self.axis], at[self.field], at[other]) = (i, j, k);
                room.drive(self.field, at, current);
            }
        }
    }
}

/// How often a value goes through 0 in a second, over two: of the last tenth of the time.
fn swings(over_time: &[[f64; 4]]) -> Option<f64> {
    let last = &over_time[over_time.len() - over_time.len() / 10..];
    let (first, end) = (last.first()?, last.last()?);
    let most = |k: usize| {
        last.iter()
            .map(|v| v[k].abs())
            .fold(0.0, kangal_field::larger)
    };
    let k = if most(2) > most(3) { 2 } else { 3 };
    let turns = last.windows(2).filter(|w| w[0][k] * w[1][k] < 0.0).count();
    (turns > 1).then(|| 0.5 * turns as f64 / (end[0] - first[0]))
}

/// Lets a pulse through. `stopped` is asked now and then; it is told the part of the
/// longest time that is over.
pub fn through(case: &Case, stopped: &mut dyn FnMut(f64) -> bool) -> Result<Through, PulseError> {
    case.check()?;
    let mut room = Room::new(case.grid, case.stuffs, case.sides())?;
    let dt = room.dt();
    let mut alone = case.alone(dt)?;
    let bricks = case.grid.bricks();
    let mut of_alone = [1; 3];
    of_alone[case.axis] = bricks[case.axis];
    let pulse = Pulse::over(case.band);
    let on = case.on;
    let (axis, field) = (case.axis, case.field);
    let free = [on.before, on.front, on.back, on.after];
    let edges: Vec<[[usize; 3]; 3]> = (case.near.iter())
        .map(|p| [0, 1, 2].map(|c| room.edge_near(c, *p)))
        .collect();
    let mut near = vec![[Complex::default(); 3]; edges.len()];
    let mut sums = vec![Sums::default(); case.at.len()];
    let mut shown = Complex::default();
    let mut over_time = Vec::new();
    // Until the pulse has left its source and gone through once nothing can be over.
    let long = on.lines[on.lines.len() - 1] - on.lines[0];
    let least = 2.0 * pulse.at() + 2.0 * long / LIGHT;
    let (mut most, mut left) = (0.0, 1.0);
    let mut is_done = false;
    for n in 1.. {
        let t = n as f64 * dt;
        let value = pulse.value(t - 0.5 * dt);
        room.step_magnetic(1.0);
        room.step_electric();
        case.drive(&mut room, bricks, value);
        alone.step_magnetic(1.0);
        alone.step_electric();
        case.drive(&mut alone, of_alone, value);

        let before = room.mean_over(field, axis, on.before);
        let after = room.mean_over(field, axis, on.after);
        let without = free.map(|i| alone.mean_over(field, axis, i));
        let turn = |f: f64| {
            let (sin, cos) = (TAU * f * t).sin_cos();
            [cos, sin]
        };
        for (s, f) in sums.iter_mut().zip(case.at) {
            let turn = turn(*f);
            s.before.add(before, turn);
            s.after.add(after, turn);
            for (own, v) in s.alone.iter_mut().zip(without) {
                own.add(v, turn);
            }
        }
        if !edges.is_empty() {
            let turn = turn(case.shown);
            shown.add(without[1], turn);
            for (sum, at) in near.iter_mut().zip(&edges) {
                for c in 0..3 {
                    sum[c].add(room.electric(c, at[c]), turn);
                }
            }
        }
        over_time.push([t, without[1], before - without[0], after]);
        if n % LOOK == 0 {
            let strength = room.strength();
            if !strength.is_finite() {
                return Err(PulseError::BadValue("a field without bound".into()));
            }
            most = kangal_field::larger(most, strength);
            left = if most > 0.0 { strength / most } else { 1.0 };
            is_done = t > least && left < LEFT;
            if is_done || t > kangal_field::larger(case.longest, least) {
                break;
            }
            if stopped(t / case.longest) {
                return Err(PulseError::Stopped);
            }
        }
    }
    let largest = over_time.iter().map(|v: &[f64; 4]| v[1].abs());
    let largest = largest.fold(0.0, kangal_field::larger);
    for v in &mut over_time {
        for own in &mut v[1..] {
            *own /= largest;
        }
    }
    let point = |(s, f): (&Sums, &f64)| {
        let [before, front, back, after] = s.alone;
        // From the plane where it is read to the face and back again. Where bricks grow a
        // wave gets a little higher one way and lower the other, so only its turn counts.
        let way = front.over(before).turn();
        let sent = s.before.less(before).over(before);
        Point {
            frequency: *f,
            back: sent.over(way.times(way)).0,
            through: s.after.over(after).times(back.over(front)).0,
        }
    };
    let rings = if is_done { None } else { swings(&over_time) };
    Ok(Through {
        points: sums.iter().zip(case.at).map(point).collect(),
        near: near.iter().map(|v| v.map(|c| c.over(shown).0)).collect(),
        over_time,
        left,
        rings,
    })
}
