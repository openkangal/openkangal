// SPDX-License-Identifier: AGPL-3.0-or-later
//! Means of a flow over time, everywhere in it: how far each value goes up and down about its
//! mean, and how strongly the pressure swings at single frequencies. Each step counts with its
//! length; nothing of the course is kept for it.

use crate::{Flow, WallValue};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Below this difference of two mean temperatures, K, a film is no quotient any more.
const EVEN: f64 = 1e-6;

/// What a flow over time was on the average.
#[derive(Clone, Debug, PartialEq)]
pub struct Means {
    /// The time it is taken over, s.
    pub from: f64,
    pub to: f64,
    /// Velocities, pressures, temperatures and the values at the walls are means; the rest is
    /// that of the end.
    pub flow: Flow,
    /// Energy of what the cells themselves see swing, m²/s²; that of the model comes on top.
    pub stir: Vec<f64>,
    /// How far the pressure goes up and down about its mean (root of the mean square), Pa: in
    /// the cells and on the pieces of the walls.
    pub swing: Vec<f64>,
    pub swing_at: Vec<f64>,
    pub tones: Vec<Tone>,
}

/// The pressure at one frequency.
#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    /// Hz.
    pub frequency: f64,
    /// Half the way from low to high, Pa: in the cells and on the pieces of the walls.
    pub cells: Vec<f64>,
    pub walls: Vec<f64>,
}

/// A mean that grows, and the sum of the squares about it.
#[derive(Clone, Copy, Default)]
struct Mean {
    middle: f64,
    squares: f64,
}

impl Mean {
    /// `weight` of the value `v`, which is the part `share` of all so far.
    fn add(&mut self, v: f64, weight: f64, share: f64) {
        let off = v - self.middle;
        self.middle += off * share;
        self.squares += weight * off * (v - self.middle);
    }
}

#[derive(Clone, Copy, Default)]
struct AtWall {
    pressure: Mean,
    shear: DVec3,
    heat: f64,
    temperatures: [f64; 2],
    film: f64,
    shine: f64,
    y_plus: f64,
}

/// The sums while the flow goes on.
pub(crate) struct Gathered {
    span: [f64; 2],
    frequencies: Vec<f64>,
    weight: f64,
    velocity: Vec<[Mean; 3]>,
    pressure: Vec<Mean>,
    temperature: Vec<f64>,
    unseen: Vec<f64>,
    walls: Vec<AtWall>,
    /// The first pressures, off which the tones are counted.
    first: [Vec<f64>; 2],
    tones: Vec<[Vec<DVec2>; 2]>,
    /// Of the weights of the tones.
    window: f64,
    /// The last flow, when it was and the half of the step that led to it: it counts with half
    /// of the next one too. Counted by the whole step before it alone, a flow that changes would
    /// have the mean of a time half a step later.
    waits: Option<(f64, f64, Flow)>,
}

impl Gathered {
    pub fn new(span: [f64; 2], frequencies: &[f64]) -> Gathered {
        Gathered {
            span,
            frequencies: frequencies.to_vec(),
            weight: 0.0,
            velocity: Vec::new(),
            pressure: Vec::new(),
            temperature: Vec::new(),
            unseen: Vec::new(),
            walls: Vec::new(),
            first: Default::default(),
            tones: Vec::new(),
            window: 0.0,
            waits: None,
        }
    }

    /// Does a step that ends at `at` count?
    pub fn begins(&self, at: f64) -> bool {
        at > self.span[0]
    }

    /// A step of `step` that ended at `at` with `flow`.
    pub fn add(&mut self, at: f64, step: f64, flow: &Flow) {
        // Only what of it lies in the span.
        let half = 0.5 * step.min(at - self.span[0]);
        match self.waits.take() {
            Some((then, before, last)) => self.count(then, before + half, &last),
            None => self.count(at, half, flow),
        }
        self.waits = Some((at, half, flow.clone()));
    }

    /// `flow` at the time `at` stands for `step`.
    fn count(&mut self, at: f64, step: f64, flow: &Flow) {
        if self.pressure.is_empty() {
            self.velocity = vec![Default::default(); flow.velocity.len()];
            self.pressure = vec![Mean::default(); flow.pressure.len()];
            self.temperature = vec![0.0; flow.temperature.len()];
            self.unseen = vec![0.0; flow.unseen.len()];
            self.walls = vec![AtWall::default(); flow.walls.len()];
            let walls = flow.walls.iter().map(|w| w.pressure).collect();
            self.first = [flow.pressure.clone(), walls];
            let none = || self.first.each_ref().map(|p| vec![DVec2::ZERO; p.len()]);
            self.tones = self.frequencies.iter().map(|_| none()).collect();
        }
        self.weight += step;
        let share = step / self.weight;
        for (own, u) in self.velocity.iter_mut().zip(&flow.velocity) {
            for (own, v) in own.iter_mut().zip(u.to_array()) {
                own.add(v, step, share);
            }
        }
        for (own, p) in self.pressure.iter_mut().zip(&flow.pressure) {
            own.add(*p, step, share);
        }
        let plain = [
            (&mut self.temperature, &flow.temperature),
            (&mut self.unseen, &flow.unseen),
        ];
        for (own, now) in plain {
            for (own, v) in own.iter_mut().zip(now) {
                *own += (v - *own) * share;
            }
        }
        for (own, w) in self.walls.iter_mut().zip(&flow.walls) {
            own.pressure.add(w.pressure, step, share);
            own.shear += (w.shear - own.shear) * share;
            own.heat += (w.heat - own.heat) * share;
            own.shine += (w.shine - own.shine) * share;
            own.film += (w.film - own.film) * share;
            own.y_plus += (w.y_plus - own.y_plus) * share;
            let [wall, fluid] = &mut own.temperatures;
            *wall += (w.temperature - *wall) * share;
            *fluid += (w.fluid_temperature - *fluid) * share;
        }
        // Weights that begin and end with nothing need no whole periods.
        let [from, to] = self.span;
        let weight = step * (1.0 - (TAU * (at - from) / (to - from)).cos());
        self.window += weight;
        for (tone, f) in self.tones.iter_mut().zip(&self.frequencies) {
            let turn = DVec2::from_angle(-TAU * f * at) * weight;
            let [cells, walls] = tone;
            let [first, first_at] = &self.first;
            for ((z, p), first) in cells.iter_mut().zip(&flow.pressure).zip(first) {
                *z += turn * (p - first);
            }
            for ((z, w), first) in walls.iter_mut().zip(&flow.walls).zip(first_at) {
                *z += turn * (w.pressure - first);
            }
        }
    }

    /// `last`: the flow at the end. `None`: no step has counted.
    pub fn means(mut self, last: &Flow) -> Option<Means> {
        if let Some((at, step, flow)) = self.waits.take() {
            self.count(at, step, &flow);
        }
        if self.weight <= 0.0 {
            return None;
        }
        let whole = self.weight;
        let swings = |m: &Mean| (m.squares.max(0.0) / whole).sqrt();
        let wall = |(w, own): (&WallValue, &AtWall)| {
            let apart = own.temperatures[0] - own.temperatures[1];
            WallValue {
                pressure: own.pressure.middle,
                shear: own.shear,
                heat: own.heat,
                temperature: own.temperatures[0],
                fluid_temperature: own.temperatures[1],
                // Of the means: the mean of a quotient says nothing.
                film: match apart.abs() > EVEN {
                    true => own.heat / apart,
                    false => own.film,
                },
                shine: own.shine,
                y_plus: own.y_plus,
                ..*w
            }
        };
        let window = self.window.max(f64::MIN_POSITIVE);
        let strong = |z: &DVec2| 2.0 * z.length() / window;
        Some(Means {
            from: self.span[0],
            to: self.span[1],
            stir: (self.velocity.iter())
                .map(|u| 0.5 * u.iter().map(|m| m.squares).sum::<f64>() / whole)
                .collect(),
            swing: self.pressure.iter().map(swings).collect(),
            swing_at: self.walls.iter().map(|w| swings(&w.pressure)).collect(),
            tones: (self.frequencies.iter().zip(&self.tones))
                .map(|(f, [cells, walls])| Tone {
                    frequency: *f,
                    cells: cells.iter().map(strong).collect(),
                    walls: walls.iter().map(strong).collect(),
                })
                .collect(),
            flow: Flow {
                velocity: (self.velocity.iter())
                    .map(|u| DVec3::from_array(u.map(|m| m.middle)))
                    .collect(),
                pressure: self.pressure.iter().map(|m| m.middle).collect(),
                temperature: self.temperature,
                unseen: self.unseen,
                walls: last.walls.iter().zip(&self.walls).map(wall).collect(),
                rounds: Vec::new(),
                ..last.clone()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Place;

    fn flow(t: f64) -> Flow {
        let wall = WallValue {
            place: Place::Wall(0),
            cell: 0,
            centre: DVec3::ZERO,
            area: DVec3::X,
            pressure: 5.0 + 0.5 * (TAU * 8.0 * t).sin(),
            shear: DVec3::Y,
            temperature: 60.0 + 10.0 * (TAU * 8.0 * t).sin(),
            fluid_temperature: 20.0,
            film: 100.0,
            // The film is stronger while the wall is warm.
            heat: (100.0 + 20.0 * (TAU * 8.0 * t).sin()) * (40.0 + 10.0 * (TAU * 8.0 * t).sin()),
            shine: 0.0,
            y_plus: 1.0,
        };
        Flow {
            velocity: vec![DVec3::new(3.0 + (TAU * 8.0 * t).cos(), 0.0, 0.0)],
            pressure: vec![2.0 + 4.0 * (TAU * 8.0 * t + 0.7).sin()],
            walls: vec![wall],
            ..Flow::default()
        }
    }

    /// Steps of unlike length over eight periods.
    #[test]
    fn means_and_tones_of_a_swing() {
        let mut g = Gathered::new([1.0, 2.0], &[8.0, 13.0]);
        let mut at = 0.0;
        let mut long = false;
        while at < 2.0 - 1e-9 {
            let step = if long { 1.2e-3 } else { 0.8e-3 };
            long = !long;
            at += step;
            // As the middle of the step, or unlike steps would shift all.
            if g.begins(at) {
                g.add(at, step, &flow(at));
            }
        }
        let m = g.means(&flow(at)).unwrap();
        assert!((m.flow.velocity[0].x - 3.0).abs() < 1e-2);
        assert!((m.stir[0] - 0.25).abs() < 3e-3, "{}", m.stir[0]);
        assert!((m.flow.pressure[0] - 2.0).abs() < 3e-2);
        assert!((m.swing[0] - 8.0f64.sqrt()).abs() < 2e-2, "{}", m.swing[0]);
        assert!((m.tones[0].cells[0] - 4.0).abs() < 4e-2, "{:?}", m.tones[0]);
        assert!((m.tones[0].walls[0] - 0.5).abs() < 5e-3, "{:?}", m.tones[0]);
        assert!(m.tones[1].cells[0] < 0.05, "{:?}", m.tones[1]);
        // The mean heat over the mean difference: 4100 / 40.
        assert!((m.flow.walls[0].film - 102.5).abs() < 0.5);
        assert_eq!(Gathered::new([1.0, 2.0], &[]).means(&flow(1.0)), None);
    }
}
