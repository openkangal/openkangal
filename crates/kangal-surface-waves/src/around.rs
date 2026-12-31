// SPDX-License-Identifier: AGPL-3.0-or-later
//! An antenna with the currents it makes on a body: fields, pattern and power.

use crate::element::{dot_c, square, Element};
use crate::{Ground, Skin, SmallAntenna};
use faer::c64;
use kangal_field::gauss;
use kangal_field::vec3::{add, norm, sub, V3};
use kangal_linsolve::in_parallel;
use kangal_waves::{C3, Z0};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug)]
pub struct Around {
    pub wave_number: f64,
    pub ground: Option<Ground>,
    /// All pieces of current, with those of the image behind the ground.
    pieces: Vec<Element>,
    /// The current on each triangle of the skin at its middle, A/mm.
    pub density: Vec<C3>,
}

/// What is sent far away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sent {
    /// W.
    pub power: f64,
    /// W per steradian into the strongest direction.
    pub strongest: f64,
    pub way: V3,
}

/// The direction at the angle `theta` from Z and `phi` about it.
pub(crate) fn direction(theta: f64, phi: f64) -> V3 {
    let (s, c) = theta.sin_cos();
    [s * phi.cos(), s * phi.sin(), c]
}

impl Around {
    /// The antenna without a body, with 1 A mm.
    pub fn alone(wave_number: f64, ground: Option<Ground>, antenna: &SmallAntenna) -> Around {
        let mut out = Around {
            wave_number,
            ground,
            pieces: Vec::new(),
            density: Vec::new(),
        };
        out.push(antenna.element());
        out
    }

    fn push(&mut self, e: Element) {
        self.pieces.push(e);
        if let Some(g) = &self.ground {
            self.pieces.push(g.element(&e));
        }
    }

    /// The same with the currents `x` across the edges of `skin`.
    pub(crate) fn with(&self, skin: &Skin, x: &[c64]) -> Around {
        let mut out = self.clone();
        for t in &skin.triangles {
            let at = |p: V3| {
                let mut sum = [c64::default(); 3];
                for (side, corner) in t.sides.iter().zip(t.corners) {
                    let Some(side) = side else { continue };
                    let own = x[side.edge] * (side.times / (2.0 * t.area));
                    let way = sub(p, corner);
                    sum.iter_mut().zip(way).for_each(|(s, w)| *s += own * w);
                }
                sum
            };
            for p in t.points() {
                let moment = at(p).map(|v| v * (t.area / 3.0));
                out.push(Element { at: p, moment });
            }
            out.density.push(at(t.centre));
        }
        out
    }

    /// The electric and the magnetic field at `p`, not nearer to the skin than its
    /// triangles are wide.
    pub fn field(&self, p: V3) -> (C3, C3) {
        let mut out = ([c64::default(); 3], [c64::default(); 3]);
        for e in &self.pieces {
            let own = e.field(self.wave_number, p);
            for k in 0..3 {
                out.0[k] += own.0[k];
                out.1[k] += own.1[k];
            }
        }
        out
    }

    /// With no question whether `s` goes into the ground.
    fn even(&self, s: V3) -> f64 {
        let mut sum = [c64::default(); 3];
        for e in &self.pieces {
            let own = e.far(self.wave_number, s);
            sum.iter_mut().zip(own).for_each(|(a, b)| *a += b);
        }
        let along = dot_c(sum, s);
        for (v, s) in sum.iter_mut().zip(s) {
            *v -= along * s;
        }
        square(sum) / (2.0 * Z0)
    }

    /// W per steradian into the direction `s` of length one.
    pub fn intensity(&self, s: V3) -> f64 {
        match &self.ground {
            Some(g) if g.above([0, 1, 2].map(|k| g.point[k] + s[k])) < -1e-9 => 0.0,
            _ => self.even(s),
        }
    }

    /// The intensities of many directions.
    pub fn intensities(&self, ways: &[V3]) -> Vec<f64> {
        let mut out = vec![0.0; ways.len()];
        let pieces: Vec<_> = ways.chunks(16).zip(out.chunks_mut(16)).collect();
        in_parallel(pieces, |(ways, out)| {
            for (way, out) in ways.iter().zip(out) {
                *out = self.intensity(*way);
            }
        });
        out
    }

    /// How far the currents reach from their middle, in 1/k.
    fn reach(&self) -> f64 {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for e in &self.pieces {
            for k in 0..3 {
                low[k] = low[k].min(e.at[k]);
                high[k] = high[k].max(e.at[k]);
            }
        }
        0.5 * self.wave_number * norm(sub(high, low))
    }

    /// The sum over all directions, by Gauss's rule from pole to pole: exact for a field
    /// whose finest part is that of currents within [`Around::reach`].
    pub fn sent(&self) -> Sent {
        let reach = self.reach();
        let rows = (reach + 4.0 * reach.cbrt()).ceil() as usize + 8;
        let columns = 2 * rows;
        let mut grid = Vec::with_capacity(rows * columns);
        let mut shares = Vec::with_capacity(rows * columns);
        for [z, share] in gauss(rows) {
            for i in 0..columns {
                grid.push(direction(z.acos(), TAU * (i as f64 + 0.5) / columns as f64));
                shares.push(share * TAU / columns as f64);
            }
        }
        let mut found = vec![0.0; grid.len()];
        let pieces: Vec<_> = grid.chunks(16).zip(found.chunks_mut(16)).collect();
        in_parallel(pieces, |(ways, out)| {
            for (way, out) in ways.iter().zip(out) {
                *out = self.even(*way);
            }
        });
        // The image sends into the half behind the ground what the first half gets.
        let half = if self.ground.is_some() { 0.5 } else { 1.0 };
        let power = half * found.iter().zip(&shares).map(|(u, s)| u * s).sum::<f64>();
        let mut out = Sent {
            power,
            strongest: 0.0,
            way: [0.0, 0.0, 1.0],
        };
        for way in grid.iter().zip(&found).filter(|g| *g.1 > 0.0) {
            if *way.1 > out.strongest && self.intensity(*way.0) > 0.0 {
                (out.strongest, out.way) = (*way.1, *way.0);
            }
        }
        self.climb(&mut out, PI / rows as f64);
        out
    }

    /// From the best point of a grid of `step` to the top itself.
    fn climb(&self, sent: &mut Sent, step: f64) {
        let mut reach = step;
        while reach > 1e-3 * step {
            let way = sent.way;
            let least = (0..3).min_by(|a, b| way[*a].abs().total_cmp(&way[*b].abs()));
            let mut axis = [0.0; 3];
            axis[least.unwrap_or(0)] = 1.0;
            let one = kangal_field::vec3::cross(way, axis);
            let one = one.map(|v| v / norm(one));
            let two = kangal_field::vec3::cross(way, one);
            let mut moved = false;
            for (side, by) in [(one, reach), (one, -reach), (two, reach), (two, -reach)] {
                let mut next = way;
                add(&mut next, by, side);
                let next = next.map(|v| v / norm(next));
                let u = self.intensity(next);
                if u > sent.strongest * (1.0 + 1e-12) {
                    (sent.strongest, sent.way, moved) = (u, next, true);
                }
            }
            if !moved {
                reach *= 0.5;
            }
        }
    }
}

impl Sent {
    /// How many times more goes into a direction with `intensity` than from an antenna
    /// that sends the same power evenly everywhere.
    pub fn over_even(&self, intensity: f64) -> f64 {
        4.0 * PI * intensity / self.power
    }
}
