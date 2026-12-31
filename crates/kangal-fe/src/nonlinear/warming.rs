// SPDX-License-Identifier: AGPL-3.0-or-later
//! The strain a body wants to take because it is warm: the same everywhere,
//! or given at its nodes. It is part of the change of volume, so each piece
//! that shares one has one free strain. Design: `docs/design/nonlinear.md`,
//! "Warm bodies".

use super::forces::Factors;
use super::setup::Ready;
use super::solid::Solid;
use crate::conditions::fitted::fitted;

/// The free strain of a body.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct FreeStrain {
    even: f64,
    /// What each piece wants besides; empty: nothing.
    more: Vec<f64>,
}

impl FreeStrain {
    pub fn of(&self, piece: usize) -> f64 {
        self.even + self.more.get(piece).unwrap_or(&0.0)
    }

    /// Do all pieces want the same, but for rounding?
    pub fn is_even(&self) -> bool {
        let least = self.more.iter().copied().fold(f64::INFINITY, f64::min);
        let most = self.more.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        self.more.is_empty() || most - least <= 1e-9 * most.abs().max(least.abs())
    }

    pub fn even(strain: f64) -> FreeStrain {
        FreeStrain {
            even: strain,
            more: Vec::new(),
        }
    }

    /// The numbers of it, for a file.
    pub fn parts(&self) -> (f64, &[f64]) {
        (self.even, &self.more)
    }

    pub fn of_parts(even: f64, more: Vec<f64>) -> FreeStrain {
        FreeStrain { even, more }
    }

    /// `a` times this and `b` times `other`.
    fn sum(&self, a: f64, other: &FreeStrain, b: f64) -> FreeStrain {
        let read = |of: &FreeStrain, i: usize| of.more.get(i).copied().unwrap_or(0.0);
        let count = self.more.len().max(other.more.len());
        let more = (0..count).map(|i| a * read(self, i) + b * read(other, i));
        FreeStrain {
            even: a * self.even + b * other.even,
            more: more.collect(),
        }
    }

    /// Between this and `last`, at `part` of the way.
    pub fn mixed(&self, last: &FreeStrain, part: f64) -> FreeStrain {
        match part {
            1.0 => last.clone(),
            _ => self.sum(1.0 - part, last, part),
        }
    }
}

impl Solid {
    /// The means over the pieces of a strain given at the nodes, fitted in each
    /// element like the thermal load of the linear case.
    pub fn over_pieces(&self, at_nodes: &[f64]) -> Vec<f64> {
        let mut of_points = Vec::with_capacity(self.count());
        for e in 0..self.elements() {
            let corners = fitted(&self.mesh, e, |n| at_nodes[n as usize]);
            let kind = self.kind(e);
            for (p, i) in self.points(e).enumerate() {
                let volume = self.volume_without_load(i);
                let each = kind.at_point(p).iter().zip(&corners);
                of_points.push(volume * each.map(|(w, c)| w * c).sum::<f64>());
            }
        }
        let whole = self.shared(&of_points).into_iter().zip(&self.volumes);
        whole
            .map(|(sum, v)| if *v > 0.0 { sum / v } else { 0.0 })
            .collect()
    }
}

impl Ready<'_> {
    /// What body `b` wants to take under these factors, from the shape in which
    /// it is without stress.
    pub fn free_strain(&self, factors: &Factors, b: usize) -> FreeStrain {
        let wanted = self.wanted(factors, b);
        if self.stand.born.cold.is_empty() {
            return wanted;
        }
        wanted.sum(1.0, &self.stand.cold(b, factors.comes), -1.0)
    }

    /// The same from its shape as drawn.
    pub fn wanted(&self, factors: &Factors, b: usize) -> FreeStrain {
        let mut out = FreeStrain::default();
        for (set, factor) in self.sets.iter().zip(&factors.loads) {
            out.even += factor * set.free[b];
            let more = &set.warm[b];
            if more.is_empty() || *factor == 0.0 {
                continue;
            }
            out.more.resize(more.len(), 0.0);
            let own = out.more.iter_mut().zip(more);
            own.for_each(|(o, m)| *o += factor * m);
        }
        out
    }
}

/// The work that warming does on the bodies between two states: the change of
/// the energy with the free strain of each piece, times its rise.
pub(super) fn work([old, new]: [&[f64]; 2], [before, after]: [&FreeStrain; 2]) -> f64 {
    let of = |(i, now): (usize, &f64)| {
        let was = old.get(i).unwrap_or(&0.0);
        0.5 * (was + now) * (after.of(i) - before.of(i))
    };
    new.iter().enumerate().map(of).sum()
}

#[cfg(test)]
#[path = "warming_tests.rs"]
mod tests;
