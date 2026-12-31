// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the added viscosity alone cannot know: that swirl and bent walls damp the fluctuations
//! or feed them (Spalart and Shur 1997, Smirnov and Menter 2009), and that they push a flow
//! into the corners of a duct (Spalart 2000). All as the turbulence modeling resource prints
//! them.

use super::layer::Layer;
use super::{Around, BETA_STAR};
use crate::scheme::Cells;
use crate::Axis;
use glam::{DMat3, DVec3};

/// What is made is damped to nothing or fed by a quarter, no more.
const FED: f64 = 1.25;
/// A difference that is worth a word.
const WORTH: f64 = 0.2;
/// Of the pull into corners.
const CORNERS: f64 = 0.3;

/// The even part of the gradient of a velocity: how the fluid is stretched, 1/s.
pub(super) fn stretch(turn: &DMat3) -> DMat3 {
    (*turn + turn.transpose()) * 0.5
}

fn spin(turn: &DMat3) -> DMat3 {
    (*turn - turn.transpose()) * 0.5
}

/// The sum of the products, place by place.
fn double(a: &DMat3, b: &DMat3) -> f64 {
    a.x_axis.dot(b.x_axis) + a.y_axis.dot(b.y_axis) + a.z_axis.dot(b.z_axis)
}

/// How fast the fluid turns, 1/s, as `fluid::rate` tells how fast it is sheared.
pub(crate) fn turning(turn: &DMat3) -> f64 {
    let w = spin(turn);
    (2.0 * double(&w, &w)).sqrt()
}

pub(super) fn trace(m: &DMat3) -> f64 {
    m.x_axis.x + m.y_axis.y + m.z_axis.z
}

pub(super) fn traceless(m: DMat3) -> DMat3 {
    m - DMat3::from_diagonal(DVec3::splat(trace(&m) / 3.0))
}

/// The stress in corners beside that of an added viscosity of 1 Pa s, Pa.
pub(super) fn in_corners(turn: &DMat3) -> DMat3 {
    let all = double(turn, turn).sqrt();
    if all <= 0.0 {
        return DMat3::ZERO;
    }
    let (rubs, turns) = (traceless(stretch(turn)) * 2.0, spin(turn) * (2.0 / all));
    (turns * rubs - rubs * turns) * -CORNERS
}

/// The matrix that takes `x` to the cross product of `rate` with it.
pub(super) fn crossed(rate: DVec3) -> DMat3 {
    DMat3::from_cols(
        rate.cross(DVec3::X),
        rate.cross(DVec3::Y),
        rate.cross(DVec3::Z),
    )
}

/// How a flow goes, as far as the corrections ask.
pub(crate) struct Goes<'a> {
    pub cells: &'a Cells<'a>,
    /// The gradient of the velocity as seen from outside, 1/s.
    pub turn: &'a [DMat3],
    pub density: &'a [f64],
    /// kg/s through each face, and as its two cells see it; empty: as it is.
    pub flux: &'a [f64],
    pub seen: &'a [[f64; 2]],
    pub frames: &'a [Option<Axis>],
}

impl<'a> Goes<'a> {
    fn of(a: &Around<'a>) -> Goes<'a> {
        Goes {
            cells: a.cells,
            turn: a.turn,
            density: a.density,
            flux: a.flux,
            seen: a.seen,
            frames: a.frames,
        }
    }

    /// How fast the stretching `s` of what passes changes on its way, 1/s². Told by what enters
    /// and leaves each cell; in a frame that turns the axes of the stretching turn along.
    fn on_the_way(&self, s: &[DMat3]) -> Vec<DMat3> {
        let cells = self.cells;
        let mut out = vec![DMat3::ZERO; s.len()];
        for (i, a, b, shape) in cells.inner() {
            let there = cells.slope_to_first(i, s[b]);
            let mean = shape.mean(s[a], there);
            let [from, to] = self.seen.get(i).copied().unwrap_or([self.flux[i]; 2]);
            out[a] += (mean - s[a]) * from;
            out[b] -= cells.slope_to_second(i, mean - there) * to;
        }
        for (i, own) in out.iter_mut().enumerate() {
            *own = *own * (1.0 / (self.density[i] * cells.volume[i]));
            if let Some(axis) = self.frames.get(i).copied().flatten() {
                let by = crossed(axis.rate);
                *own += by * s[i] + s[i] * by.transpose();
            }
        }
        out
    }
}

/// The stretching over the turning, and twice the turning into the way the stretching
/// changes, 1/s⁴.
struct Bend {
    ratio: f64,
    turns: f64,
    /// Rate of shear and of turning, 1/s.
    sheared: f64,
    spins: f64,
}

/// `changes`: the stretching, along the way and with time, 1/s².
fn bend(turn: &DMat3, changes: &DMat3) -> Bend {
    let (s, w) = (stretch(turn), spin(turn));
    let sheared = (2.0 * double(&s, &s)).sqrt();
    let spins = (2.0 * double(&w, &w)).sqrt();
    Bend {
        ratio: sheared / spins.max(1e-30),
        turns: 2.0 * double(&(w * s), changes),
        sheared,
        spins,
    }
}

/// `2 q / (1 + q) (1 - atan(c g))`, twice, less one: 1 where nothing bends.
fn factor(ratio: f64, turns: f64, sharp: f64) -> f64 {
    2.0 * (2.0 * ratio / (1.0 + ratio)) * (1.0 - (sharp * turns).atan()) - 1.0
}

/// What the usual equations and the tunable ones multiply what is made with.
fn of_usual(b: &Bend, omega: f64) -> f64 {
    if b.spins <= 1e-12 * omega {
        // Stretched and not turned: as in a flow that meets a wall, where nothing bends.
        return 1.0;
    }
    let size = (b.sheared.powi(2)).max(BETA_STAR * omega * omega).sqrt();
    factor(b.ratio, b.turns / (b.spins * size.powi(3)), 2.0).clamp(0.0, FED)
}

/// The same of the quick equation, which has no limits.
fn of_quick(b: &Bend) -> f64 {
    let size = 0.5 * (b.sheared.powi(2) + b.spins.powi(2));
    if size <= 0.0 || b.spins <= 1e-6 * b.sheared {
        return 1.0;
    }
    factor(b.ratio, b.turns / (size * size), 12.0)
}

/// The factor of each cell, evened once with its neighbours, and 1 in the cells at walls.
fn all(a: &Around, w: &Layer, one: impl Fn(usize, &Bend) -> f64) -> Vec<f64> {
    let stretched: Vec<DMat3> = a.turn.iter().map(stretch).collect();
    let mut way = Goes::of(a).on_the_way(&stretched);
    for (i, (way, s)) in way.iter_mut().zip(&stretched).enumerate() {
        *way += w.changes(a, i, s);
    }
    let mut own: Vec<f64> = (a.turn.iter().zip(&way).enumerate())
        .map(|(i, (turn, way))| one(i, &bend(turn, way)))
        .collect();
    let mut count = vec![1.0; own.len()];
    let before = own.clone();
    for (_, a, b, _) in a.cells.inner() {
        own[a] += before[b];
        own[b] += before[a];
        count[a] += 1.0;
        count[b] += 1.0;
    }
    (own.iter().zip(count).zip(&w.at))
        .map(|((sum, count), wall)| match wall {
            Some(_) => 1.0,
            None => sum / count,
        })
        .collect()
}

pub(super) fn usual(a: &Around, w: &Layer, omega: &[f64]) -> Vec<f64> {
    all(a, w, |i, b| of_usual(b, omega[i]))
}

pub(super) fn quick(a: &Around, w: &Layer) -> Vec<f64> {
    all(a, w, |_, b| of_quick(b))
}

/// The part of the room in which bends would change by more than a fifth what is made of the
/// fluctuations: only where these are of any size, `stirs` being the added viscosity over that
/// of the fluid.
pub(crate) fn share(goes: &Goes, omega: &[f64], stirs: &[f64]) -> f64 {
    let stretched: Vec<DMat3> = goes.turn.iter().map(stretch).collect();
    let way = goes.on_the_way(&stretched);
    let volume = goes.cells.volume;
    let (mut part, mut whole) = (0.0, 0.0);
    for i in 0..way.len() {
        whole += volume[i];
        let own = of_usual(&bend(&goes.turn[i], &way[i]), omega[i]);
        if stirs[i] > 1.0 && (own - 1.0).abs() > WORTH {
            part += volume[i];
        }
    }
    part / whole.max(f64::MIN_POSITIVE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `rows[i][j]`: the i-th part of the velocity along the j-th axis.
    fn matrix(rows: [[f64; 3]; 3]) -> DMat3 {
        DMat3::from_cols_array_2d(&rows).transpose()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }

    #[test]
    fn even_shear_gives_the_stresses_of_corners() {
        let turn = matrix([[0.0, 1.0, 0.0], [0.0; 3], [0.0; 3]]);
        let t = in_corners(&turn);
        near(t.x_axis.x, -0.6);
        near(t.y_axis.y, 0.6);
        near(t.z_axis.z, 0.0);
        near(t.y_axis.x, 0.0);
        assert_eq!(in_corners(&DMat3::ZERO), DMat3::ZERO);
    }

    /// Rings: speed `r^n` about the z axis at r = 1, seen at the x axis. The stretching keeps
    /// its size and turns with the way round.
    fn ring(n: f64) -> (DMat3, DMat3) {
        let turn = matrix([[0.0, -1.0, 0.0], [n, 0.0, 0.0], [0.0; 3]]);
        let by = crossed(DVec3::Z);
        let s = stretch(&turn);
        (turn, by * s + s * by.transpose())
    }

    #[test]
    fn rings_damp_or_feed_as_worked_out_by_hand() {
        for (n, usual, quick) in [(3.0, -0.7139, -1.1208), (-3.0, 2.9031, 5.1761)] {
            let (turn, way) = ring(n);
            let b = bend(&turn, &way);
            // Small `omega`: the size is that of the shear.
            let g = b.turns / (b.spins * b.sheared.powi(3));
            near(factor(b.ratio, g, 2.0), usual);
            near(of_usual(&b, 1e-3), f64::clamp(usual, 0.0, FED));
            near(of_quick(&b), quick);
        }
    }

    #[test]
    fn a_frame_that_turns_counts_as_a_bend() {
        for (rate, expected) in [(0.0, 1.0), (-0.25, -0.1418), (0.25, 2.9031)] {
            let by = crossed(DVec3::Z * rate);
            // Even shear as seen from the frame, and from outside.
            let own = matrix([[0.0, 1.0, 0.0], [0.0; 3], [0.0; 3]]);
            let (turn, s) = (own + by, stretch(&own));
            let b = bend(&turn, &(by * s + s * by.transpose()));
            let g = b.turns / (b.spins * b.sheared.powi(3));
            near(factor(b.ratio, g, 2.0), expected);
        }
    }
}
