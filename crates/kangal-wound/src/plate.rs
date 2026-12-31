// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat of the reaction through the thickness of a laminate between two faces that
//! follow the oven.

use crate::error::WoundError;
use crate::rate::{Glass, Rate};

/// Temperatures of the oven by rising time: s and K, straight between.
#[derive(Clone, Debug, PartialEq)]
pub struct Oven(pub Vec<[f64; 2]>);

impl Oven {
    pub fn at(&self, t: f64) -> f64 {
        let all = &self.0;
        let next = all.partition_point(|p| p[0] <= t);
        match (next.checked_sub(1).map(|i| all[i]), all.get(next)) {
            (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]),
            (Some(a), None) => a[1],
            (None, b) => b.map_or(f64::NAN, |b| b[1]),
        }
    }

    fn end(&self) -> f64 {
        self.0.last().map_or(0.0, |p| p[0])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    /// mm.
    pub thickness: f64,
    /// Of the laminate: kg/m³, J/(kg K), and W/(m K) through it.
    pub density: f64,
    pub capacity: f64,
    pub conducts: f64,
    /// The share of fibres in its volume.
    pub fibres: f64,
    /// kg/m³, and the heat of the reaction in J per kg of resin.
    pub resin_density: f64,
    pub heat: f64,
    pub rate: Rate,
    pub glass: Glass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// s.
    pub time: f64,
    /// K.
    pub oven: f64,
    pub middle: f64,
    /// In the middle and beside the face.
    pub cured: [f64; 2],
    /// Of the middle, K.
    pub glass: f64,
}

/// When the resin in the middle became a glass for good.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Set {
    pub time: f64,
    pub temperature: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cured {
    pub course: Vec<Moment>,
    /// How far the middle was above the oven at most, K, and when.
    pub above: (f64, f64),
    pub hottest: f64,
    /// `None`: at the end it is still soft, or it never was.
    pub set: Option<Set>,
    /// What does not add up between the heat in it, what came in and that of the
    /// reaction, over the last.
    pub balance: f64,
}

/// Layers over the half thickness.
const CELLS: usize = 20;
/// s.
const LONGEST: f64 = 10.0;
const SHORTEST: f64 = 1e-4;
/// The most a step may cure, and change the temperature by, K.
const CURES: f64 = 0.05;
const WARMS: f64 = 5.0;
/// Rounds of cure and temperature in a step, until it moves by less than this, K.
const ROUNDS: usize = 4;
const STILL: f64 = 0.1;
/// Steps are kept for the course as long as there are not more.
const MOST: usize = 2_000_000;

struct State {
    warm: Vec<f64>,
    cured: Vec<f64>,
}

impl Plate {
    fn check(&self, oven: &Oven) -> Result<(), WoundError> {
        self.rate.check()?;
        let above = [
            self.thickness,
            self.density,
            self.capacity,
            self.conducts,
            self.resin_density,
        ];
        let good = above.iter().all(|v| *v > 0.0 && v.is_finite())
            && (0.0..1.0).contains(&self.fibres)
            && self.heat >= 0.0;
        if !good {
            return Err(WoundError::bad("the values of the laminate cannot be used"));
        }
        let rises = oven.0.windows(2).all(|w| w[1][0] > w[0][0]);
        if oven.0.len() < 2 || !rises || !oven.0.iter().all(|p| p[1] > 0.0) {
            return Err(WoundError::bad(
                "the oven needs two or more temperatures by rising time",
            ));
        }
        Ok(())
    }

    /// The heat of the whole reaction over that of a degree, K.
    fn rise(&self) -> f64 {
        (1.0 - self.fibres) * self.resin_density * self.heat / (self.density * self.capacity)
    }

    /// One step, or `None` when it is too long. The heat given is exactly that of
    /// what was cured.
    fn step(&self, from: &State, dt: f64, oven: f64) -> Option<State> {
        // m.
        let h = 0.5e-3 * self.thickness / CELLS as f64;
        let r = dt * self.conducts / (self.density * self.capacity * h * h);
        let rise = self.rise();
        let mut last = from.warm.clone();
        for _ in 0..ROUNDS {
            let cured: Vec<f64> = (0..CELLS)
                .map(|i| {
                    let mean = 0.5 * (from.warm[i] + last[i]);
                    self.rate.after(from.cured[i], mean, dt)
                })
                .collect();
            let gain = |i: usize| cured[i] - from.cured[i];
            if (0..CELLS).any(|i| !(gain(i) <= CURES)) {
                return None;
            }
            let mut right: Vec<f64> = (0..CELLS).map(|i| from.warm[i] + rise * gain(i)).collect();
            right[CELLS - 1] += 2.0 * r * oven;
            let warm = even_out(r, right);
            let moved = largest(&warm, &last);
            if largest(&warm, &from.warm) > WARMS {
                return None;
            }
            if moved < STILL {
                return Some(State { warm, cured });
            }
            last = warm;
        }
        None
    }
}

fn largest(a: &[f64], b: &[f64]) -> f64 {
    let off = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    off.fold(0.0, kangal_field::larger)
}

/// Solves the backward step: no heat goes through the middle, which is the first
/// cell; the face is half a cell from the last.
fn even_out(r: f64, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    let own = |i: usize| match i {
        0 => 1.0 + r,
        i if i + 1 == n => 1.0 + 3.0 * r,
        _ => 1.0 + 2.0 * r,
    };
    let mut over = vec![0.0; n];
    let mut pivot = own(0);
    b[0] /= pivot;
    for i in 1..n {
        over[i - 1] = -r / pivot;
        pivot = own(i) + r * over[i - 1];
        b[i] = (b[i] + r * b[i - 1]) / pivot;
    }
    for i in (0..n - 1).rev() {
        b[i] -= over[i] * b[i + 1];
    }
    b
}

/// The cure of `plate`, raw and as warm as the oven at the start, through all of
/// `oven`.
pub fn cured(plate: &Plate, oven: &Oven) -> Result<Cured, WoundError> {
    plate.check(oven)?;
    let start = oven.at(0.0);
    let mut now = State {
        warm: vec![start; CELLS],
        cured: vec![0.0; CELLS],
    };
    let moment = |time: f64, s: &State| Moment {
        time,
        oven: oven.at(time),
        middle: s.warm[0],
        cured: [s.cured[0], s.cured[CELLS - 1]],
        glass: plate.glass.at(s.cured[0]),
    };
    let mut out = Cured {
        course: vec![moment(0.0, &now)],
        above: (0.0, 0.0),
        hottest: start,
        set: None,
        balance: 0.0,
    };
    let (mut time, mut dt, end) = (0.0, LONGEST, oven.end());
    let h = 0.5e-3 * plate.thickness / CELLS as f64;
    let holds = plate.density * plate.capacity;
    let mut came = 0.0;
    while time < end * (1.0 - 1e-12) {
        let step = dt.min(end - time);
        let face = oven.at(time + step);
        let Some(next) = plate.step(&now, step, face) else {
            dt = 0.5 * step;
            if dt < SHORTEST || out.course.len() > MOST {
                return Err(WoundError::bad(
                    "the reaction runs away faster than it can be followed",
                ));
            }
            continue;
        };
        time += step;
        came += 2.0 * step * plate.conducts / h * (face - next.warm[CELLS - 1]);
        let before = out.course.last().map(|m| m.middle > m.glass);
        let m = moment(time, &next);
        match (before, m.middle > m.glass) {
            (Some(true), false) => {
                out.set = Some(Set {
                    time,
                    temperature: m.middle,
                });
            }
            (_, true) => out.set = None,
            _ => {}
        }
        if m.middle - m.oven > out.above.0 {
            out.above = (m.middle - m.oven, time);
        }
        out.hottest = kangal_field::larger(out.hottest, m.middle);
        out.course.push(m);
        now = next;
        dt = LONGEST.min(2.0 * step.max(SHORTEST));
    }
    let stored: f64 = now.warm.iter().map(|t| holds * h * (t - start)).sum();
    let made: f64 = now.cured.iter().map(|q| holds * h * plate.rise() * q).sum();
    if made > 0.0 {
        out.balance = (stored - came - made) / made;
    }
    Ok(out)
}
