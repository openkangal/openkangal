// SPDX-License-Identifier: AGPL-3.0-or-later
//! The friction at mirrors in the equations of the velocity.

use crate::linear::{sweep, Matrix};
use glam::DVec3;

/// At each piece of a mirror its cell, and what more stands on the diagonal of each part of its
/// velocity. A mirror rubs only at what goes square to it. Counted on the one diagonal of all
/// three parts it held the rest back too, and all the more the thinner a slice is: a flow along
/// it crept for thousands of rounds.
#[derive(Default)]
pub(crate) struct Mirrors(Vec<(u32, DVec3)>);

impl Mirrors {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `rub`: what a mirror that looks along `unit` pulls at the velocity into it, kg/s.
    pub fn add(&mut self, cell: usize, unit: DVec3, rub: f64) {
        // No less than the part of a slanted one that goes from part to part.
        let n = unit.abs();
        self.0.push((cell as u32, n * (n.element_sum() * rub)));
    }

    /// For equations that take all three parts at once: each piece with its largest part.
    pub fn whole(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.0
            .iter()
            .map(|(c, own)| (*c as usize, own.max_element()))
    }

    /// Sweeps over each part of the velocity by itself, until the part `until` of what was off
    /// is left, or so often. `held`: what the mirrors add acts on the change of `u` alone, for
    /// the load tells the rest.
    pub fn solve(
        &self,
        m: &Matrix,
        load: &[DVec3],
        u: &mut [DVec3],
        (until, most, held): (f64, usize, bool),
    ) {
        let mut left = vec![0.0; u.len()];
        let mut m = m.clone();
        for way in 0..3 {
            let mut new: Vec<f64> = u.iter().map(|u| u[way]).collect();
            let mut load: Vec<f64> = load.iter().map(|l| l[way]).collect();
            for (c, own) in &self.0 {
                let c = *c as usize;
                m.add_diag(c, own[way]);
                if held {
                    load[c] += own[way] * new[c];
                }
            }
            let mut off = |x: &[f64]| {
                m.residual(&load, x, &mut left);
                left.iter().map(|v| v.abs()).sum::<f64>()
            };
            let first = off(&new);
            // A part that is nothing, as across a slice, is left as it is.
            if first > 0.0 {
                for _ in 0..most {
                    sweep(&m, &load, &mut new);
                    if off(&new) <= until * first {
                        break;
                    }
                }
            }
            for (c, own) in &self.0 {
                m.add_diag(*c as usize, -own[way]);
            }
            u.iter_mut().zip(new).for_each(|(u, v)| u[way] = v);
        }
    }
}
