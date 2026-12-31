// SPDX-License-Identifier: AGPL-3.0-or-later
//! An open end: a layer of bricks before metal in which a wave dies out and hardly turns
//! back (J. B. Schneider, Understanding the FDTD Method, 11.98 to 11.132): each slope
//! across it gets a memory of its own.

use crate::bricks::LAYER;

/// The power with which the layer grows, tried for bricks of 1 mm from 0.5 to 10 GHz: ten
/// bricks send back less than -100 dB.
const POWER: i32 = 4;
/// Of the best loss at the wall, times `POWER + 1`.
const MOST: f64 = 0.8 * (POWER as f64 + 1.0);

/// A place in the layer: its number along the axis, and how much its memory keeps.
type Place = (usize, f64);

pub(crate) struct Layer {
    axis: usize,
    nodes: Vec<Place>,
    halves: Vec<Place>,
    /// Values across the layer.
    across: usize,
    of_e: [Vec<f64>; 2],
    of_h: [Vec<f64>; 2],
}

/// How the fields lie in memory.
pub(crate) struct Laid<'a> {
    pub bricks: [usize; 3],
    pub stride: [usize; 3],
    /// One over the size of the bricks, and over the ways between their middles.
    pub bricks_by: &'a [Vec<f64>; 3],
    pub between_by: &'a [Vec<f64>; 3],
}

impl Layer {
    /// `run`: the way of light in a step, mm. `size`: of the bricks of the layer.
    pub fn new(axis: usize, high: bool, bricks: [usize; 3], run: f64, size: f64) -> Layer {
        let n = bricks[axis];
        let deep = |g: f64| (-MOST * g.powi(POWER) * run / size).exp();
        let place = |k: usize| if high { n - k } else { k };
        let part = |from_wall: f64| (LAYER as f64 - from_wall) / LAYER as f64;
        // At the wall itself stands metal.
        let nodes = (1..LAYER).map(|k| (place(k), deep(part(k as f64))));
        let halves = (0..LAYER).map(|k| {
            let at = if high { n - 1 - k } else { k };
            (at, deep(part(k as f64 + 0.5)))
        });
        let (nodes, halves): (Vec<_>, Vec<_>) = (nodes.collect(), halves.collect());
        let across = (bricks[(axis + 1) % 3] + 1) * (bricks[(axis + 2) % 3] + 1);
        Layer {
            axis,
            across,
            of_e: [0, 1].map(|_| vec![0.0; nodes.len() * across]),
            of_h: [0, 1].map(|_| vec![0.0; halves.len() * across]),
            nodes,
            halves,
        }
    }

    /// Calls `run(value, place)` for all across the layer at `at`.
    fn each(&self, laid: &Laid, at: usize, mut run: impl FnMut(usize, usize)) {
        let [a, b, c] = [0, 1, 2].map(|k| (self.axis + k) % 3);
        let mut t = 0;
        for j in 0..=laid.bricks[b] {
            for k in 0..=laid.bricks[c] {
                run(
                    t,
                    at * laid.stride[a] + j * laid.stride[b] + k * laid.stride[c],
                );
                t += 1;
            }
        }
    }

    /// After the step of the magnetic field; `by`: of a slope of `e`, in empty space.
    pub fn after_h(&mut self, laid: &Laid, e: &[Vec<f64>; 3], h: &mut [Vec<f64>; 3], by: f64) {
        let [a, b, c] = [0, 1, 2].map(|k| (self.axis + k) % 3);
        let next = laid.stride[a];
        let mut held = std::mem::take(&mut self.of_h);
        for (m, (i, keep)) in self.halves.iter().enumerate() {
            let slope = laid.bricks_by[a][*i];
            let first = m * self.across;
            // Beyond the last brick `b` or `c` both fields are 0 and stay so.
            self.each(laid, *i, |t, g| {
                let own = &mut held[0][first + t];
                *own = keep * *own + (keep - 1.0) * (e[c][g + next] - e[c][g]) * slope;
                h[b][g] += by * *own;
                let own = &mut held[1][first + t];
                *own = keep * *own + (keep - 1.0) * (e[b][g + next] - e[b][g]) * slope;
                h[c][g] -= by * *own;
            });
        }
        self.of_h = held;
    }

    /// After the step of the electric field; `by`: of a slope of `h`, by place.
    pub fn after_e(
        &mut self,
        laid: &Laid,
        h: &[Vec<f64>; 3],
        e: &mut [Vec<f64>; 3],
        by: &[Vec<f64>; 3],
    ) {
        let [a, b, c] = [0, 1, 2].map(|k| (self.axis + k) % 3);
        let next = laid.stride[a];
        let mut held = std::mem::take(&mut self.of_e);
        for (m, (i, keep)) in self.nodes.iter().enumerate() {
            let slope = laid.between_by[a][*i];
            let first = m * self.across;
            self.each(laid, *i, |t, g| {
                let own = &mut held[0][first + t];
                *own = keep * *own + (keep - 1.0) * (h[c][g] - h[c][g - next]) * slope;
                e[b][g] -= by[b][g] * *own;
                let own = &mut held[1][first + t];
                *own = keep * *own + (keep - 1.0) * (h[b][g] - h[b][g - next]) * slope;
                e[c][g] += by[c][g] * *own;
            });
        }
        self.of_e = held;
    }
}
