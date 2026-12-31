// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wheel at rest under loads that differ from sector to sector, computed on
//! one of them (docs/design/loaded-states.md, "Loads that differ").
//!
//! With `f_j` the load of sector `j` in its own axes, `t` a turn over the
//! number `n` of sectors: `f_j = sum_h (fa_h cos(h j t) - fb_h sin(h j t))`.
//! Every wave `h` is solved by itself on two copies of the sector, and
//! `u_j = sum_h (a_h cos(h j t) - b_h sin(h j t))`.

use super::assembled::Assembled;
use super::parts::Added;
use super::sector_stress::{together, Cuts, Voigt};
use super::{LoadedError, Sector, Subject};
use crate::conditions::vector::norm;
use crate::system::SolveOptions;
use crate::{load_vector, recover_with, Problem, Solution};
use kangal_linsolve::SolveError;
use std::sync::Arc;

/// Loads that act on every sector with a part of their own.
#[derive(Clone, Debug)]
pub struct SectorLoad {
    /// Three values per node, in the axes of a sector.
    pub forces: Vec<f64>,
    /// How many times of them each sector carries, one for each.
    pub parts: Vec<f64>,
}

/// A wave of the answer.
#[derive(Clone, Debug)]
struct Wave {
    h: usize,
    /// The copies `a` and `b`; `b` is empty for no waves and for half the
    /// number of sectors.
    copies: [Vec<f64>; 2],
}

/// The wheel under loads that differ.
#[derive(Clone, Debug)]
pub struct UnlikeState {
    count: usize,
    waves: Vec<Wave>,
    /// The largest that is left of the equations of a wave over its loads.
    pub remainder: f64,
}

/// A load this much smaller than the largest is what rounding left.
const NOTHING: f64 = 1e-12;

/// The parts of the copies `a` and `b` of wave `h` in sector `j`.
fn parts(h: usize, j: usize, count: usize) -> [f64; 2] {
    // The whole turns are taken out first: exact for many sectors too.
    let angle = std::f64::consts::TAU * ((h * j) % count) as f64 / count as f64;
    [angle.cos(), -angle.sin()]
}

/// Solves the wheel under the loads of the sector's problem, which every
/// sector has, and `more`. What holds it is the same on all sectors.
pub fn unlike_state(
    sector: Sector,
    more: &[SectorLoad],
    options: &SolveOptions,
) -> Result<UnlikeState, LoadedError> {
    sector.check(0)?;
    let (count, size) = (sector.count, 3 * sector.mesh.nodes.len());
    let sound =
        |l: &SectorLoad| l.forces.len() == size && l.parts.len() == count && all_finite(&l.parts);
    if !more.iter().all(sound) {
        return Err(LoadedError::BadInput("the loads of the sectors"));
    }
    let alike = load_vector(sector.mesh, sector.problem)?;
    let mut waves = Vec::new();
    for h in 0..=sector.most_diameters() {
        let copies = sector.copies(h);
        let mut load = vec![0.0; copies * size];
        if h == 0 {
            load.copy_from_slice(&alike);
        }
        for l in more {
            let mut own = [0.0; 2];
            for (j, part) in l.parts.iter().enumerate() {
                let by = parts(h, j, count);
                (0..copies).for_each(|c| own[c] += part * by[c] * copies as f64 / count as f64);
            }
            for (c, own) in own.iter().enumerate().take(copies) {
                let to = load[c * size..].iter_mut();
                to.zip(&l.forces).for_each(|(to, f)| *to += own * f);
            }
        }
        waves.push((h, load));
    }
    let largest = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let least = NOTHING
        * waves
            .iter()
            .map(|w| largest(&w.1))
            .fold(0.0, kangal_field::larger);
    waves.retain(|w| largest(&w.1) > least);
    let mut out = UnlikeState {
        count,
        waves: Vec::with_capacity(waves.len()),
        remainder: 0.0,
    };
    for (h, load) in waves {
        let subject = Subject::Wave { sector, h };
        let assembled = Assembled::new(&subject, &Added::default(), options)
            .map_err(|e| super::buckling::not_positive(e, false))?;
        let b = assembled.gather(&load);
        let q = assembled
            .solve_all(std::slice::from_ref(&b), options.stopped)?
            .swap_remove(0);
        let mut met = vec![0.0; b.len()];
        assembled.apply(&q, &mut met);
        if largest(&b) > 0.0 {
            out.remainder = out.remainder.max(super::buckling::over(&b, &met));
        }
        let mut a = assembled.expand(&q);
        a.truncate(load.len());
        let b = a.split_off(size);
        out.waves.push(Wave { h, copies: [a, b] });
    }
    Ok(out)
}

fn all_finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

impl UnlikeState {
    /// The numbers of waves around the wheel the loads have.
    pub fn waves(&self) -> impl Iterator<Item = usize> + '_ {
        self.waves.iter().map(|w| w.h)
    }

    /// Three values per node of sector `j`, in its own axes.
    pub fn displacement(&self, nodes: usize, j: usize) -> Vec<f64> {
        let mut out = vec![0.0; 3 * nodes];
        for w in &self.waves {
            for (copy, part) in w.copies.iter().zip(parts(w.h, j, self.count)) {
                out.iter_mut().zip(copy).for_each(|(o, x)| *o += part * x);
            }
        }
        out
    }

    /// Calls `visit` for every sector with its number, its displacement and its
    /// stress (xx yy zz yz xz xy) at every node, averaged over its elements in
    /// the wheel, all in its own axes.
    pub fn each_sector(
        &self,
        sector: &Sector,
        stopped: &dyn Fn() -> bool,
        visit: &mut dyn FnMut(usize, Vec<f64>, Vec<Voigt>),
    ) -> Result<(), LoadedError> {
        // The strain it takes by itself is the same in every sector.
        let cold = Problem {
            placed: (sector.problem.placed.as_ref()).map(|p| Arc::new(p.unstrained())),
            ..sector.problem.clone()
        };
        let nodes = sector.mesh.nodes.len();
        let zero = || vec![0.0; 3 * nodes];
        let recover = |problem: &Problem, u: &[f64]| -> Result<Vec<Voigt>, LoadedError> {
            let own = Solution {
                displacement: u.to_vec(),
                reaction: zero(),
            };
            Ok(recover_with(sector.mesh, problem, &own, stopped)?.nodal)
        };
        // `[h, copy, stress]`; that of no waves has the strain of the warmth.
        let mut stresses: Vec<(usize, usize, Vec<Voigt>)> = Vec::new();
        if !self.waves.iter().any(|w| w.h == 0) {
            stresses.push((0, 0, recover(sector.problem, &zero())?));
        }
        for w in &self.waves {
            let problem = if w.h == 0 { sector.problem } else { &cold };
            for (c, copy) in w.copies.iter().enumerate().filter(|c| !c.1.is_empty()) {
                stresses.push((w.h, c, recover(problem, copy)?));
            }
        }
        let stress = |j: usize, n: usize| {
            let mut out = [0.0; 6];
            for (h, c, all) in &stresses {
                let part = parts(*h, j, self.count)[*c];
                out.iter_mut().zip(all[n]).for_each(|(o, s)| *o += part * s);
            }
            out
        };
        let motion = |j: usize, n: usize| {
            let mut out = [0.0; 3];
            for w in &self.waves {
                let by = parts(w.h, j, self.count);
                for (copy, part) in w.copies.iter().zip(by).filter(|c| !c.0.is_empty()) {
                    (0..3).for_each(|k| out[k] += part * copy[3 * n + k]);
                }
            }
            out
        };
        let cuts = Cuts::of(sector)?;
        let on_axis = cuts.on_axis(&stress);
        let (mut apart, mut largest) = (0.0f64, 0.0f64);
        for j in 0..self.count {
            if stopped() {
                return Err(SolveError::Stopped.into());
            }
            let u = self.displacement(nodes, j);
            let length = |v: &[f64]| norm([v[0], v[1], v[2]]);
            largest = u.chunks_exact(3).map(length).fold(largest, f64::max);
            let mut own: Vec<Voigt> = (0..nodes).map(|n| stress(j, n)).collect();
            let off = cuts.join(&mut own, j, &stress, &motion, &on_axis);
            apart = kangal_field::larger(apart, off);
            visit(j, u, own);
        }
        together(apart, largest)
    }
}
