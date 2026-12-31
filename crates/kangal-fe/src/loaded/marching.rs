// SPDX-License-Identifier: AGPL-3.0-or-later
//! A held structure followed over time step by step, for others that go the steps with it
//! and may ask for one several times: a fluid that pushes it
//! (`docs/design/flow-structure.md`).
//!
//! Second order backwards in time, as the flow goes: speed and acceleration are told by the
//! new value and the last two, and the first step is of first order. Motions much faster
//! than the step die away and never grow.

use super::assembled::Assembled;
use super::parts::{Added, PerPair, EVEN};
use super::{LoadedError, Subject};
use crate::system::SolveOptions;

/// How much the new value and the last two weigh in a rate, 1/s: a rate is the first times
/// the new value less the others times the last two.
pub type Weights = (f64, [f64; 2]);

/// Displacement and speed at one moment, over the unknowns.
#[derive(Clone)]
struct Moment {
    x: Vec<f64>,
    v: Vec<f64>,
}

pub struct Marching<'a> {
    subject: Subject<'a>,
    options: SolveOptions<'a>,
    mass: PerPair,
    nodes: usize,
    /// The equations at rest.
    still: Assembled,
    /// Those of a step whose new value weighs so much.
    moving: Option<(f64, Assembled)>,
    /// The newest first; two at most.
    past: Vec<Moment>,
    tried: Option<Moment>,
}

impl<'a> Marching<'a> {
    /// `subject` must be held at rest; it starts from the displacement the `forces` on its
    /// nodes, three each, give it at rest.
    pub fn new(
        subject: Subject<'a>,
        densities: &[f64],
        forces: &[f64],
        options: SolveOptions<'a>,
    ) -> Result<Marching<'a>, LoadedError> {
        subject.check()?;
        let mass = PerPair::mass_of(&subject, densities, options.stopped)?;
        let still = Assembled::new(&subject, &Added::default(), &options)?;
        let mut out = Marching {
            nodes: subject.meshes().iter().map(|m| m.nodes.len()).sum(),
            subject,
            options,
            mass,
            still,
            moving: None,
            past: Vec::new(),
            tried: None,
        };
        let x = out.resting(forces)?;
        let v = vec![0.0; x.len()];
        out.past.push(Moment { x, v });
        Ok(out)
    }

    fn resting(&self, forces: &[f64]) -> Result<Vec<f64>, LoadedError> {
        let load = self.gather(forces)?;
        let mut x = (self.still).solve_all(&[load], self.options.stopped)?;
        Ok(x.pop().unwrap_or_default())
    }

    /// The displacement of the nodes at rest under these forces on them.
    pub fn at_rest(&self, forces: &[f64]) -> Result<Vec<f64>, LoadedError> {
        Ok(self.expand(&self.resting(forces)?))
    }

    /// The displacement of the nodes at the last step taken, three each.
    pub fn now(&self) -> Vec<f64> {
        self.expand(&self.past[0].x)
    }

    /// The displacement the nodes are expected to have after a step of `step` s, by the last
    /// speeds: of second order from the second step on.
    pub fn expected(&self, step: f64) -> Vec<f64> {
        let parts = match self.past.len() {
            1 => [1.0, 0.0],
            _ => [1.5, -0.5],
        };
        let mut x = self.past[0].x.clone();
        for (old, part) in self.past.iter().zip(parts) {
            x.iter_mut()
                .zip(&old.v)
                .for_each(|(x, v)| *x += part * step * v);
        }
        self.expand(&x)
    }

    /// The displacement of the nodes at the end of the step that comes under these forces on
    /// the nodes. It may be asked for again with others.
    pub fn attempt(
        &mut self,
        (new, old): Weights,
        forces: &[f64],
    ) -> Result<Vec<f64>, LoadedError> {
        if self.moving.as_ref().is_none_or(|m| m.0 != new) {
            // The old factor goes first: there may be no room for two.
            self.moving = None;
            let mut added = Added::default();
            added.push(&self.mass, EVEN.map(|e| e * new * new));
            let made = Assembled::new(&self.subject, &added, &self.options)?;
            self.moving = Some((new, made));
        }
        let sum = |of: &dyn Fn(&Moment) -> &Vec<f64>| -> Vec<f64> {
            let mut out = vec![0.0; self.still.size()];
            for (m, w) in self.past.iter().zip(old) {
                out.iter_mut().zip(of(m)).for_each(|(o, x)| *o += w * x);
            }
            out
        };
        let (x_old, v_old) = (sum(&|m| &m.x), sum(&|m| &m.v));
        // M (new v - v_old) + K x = f with v = new x - x_old.
        let carried: Vec<f64> = (x_old.iter().zip(&v_old))
            .map(|(x, v)| new * x + v)
            .collect();
        let along = self.still.expand(&carried);
        let mut slow = vec![0.0; along.len()];
        self.mass.apply(&along, &mut slow);
        let mut load = self.gather(forces)?;
        (load.iter_mut().zip(self.still.gather(&slow))).for_each(|(l, s)| *l += s);
        let Some((_, moving)) = &self.moving else {
            return Err(LoadedError::BadInput("the step in time"));
        };
        let mut x = moving.solve_all(&[load], self.options.stopped)?;
        let x = x.pop().unwrap_or_default();
        let v = (x.iter().zip(&x_old)).map(|(x, o)| new * x - o).collect();
        let out = self.expand(&x);
        self.tried = Some(Moment { x, v });
        Ok(out)
    }

    /// Takes the last try as the step.
    pub fn accept(&mut self) {
        if let Some(m) = self.tried.take() {
            self.past.insert(0, m);
            self.past.truncate(2);
        }
    }

    /// The mass of all bodies.
    pub fn total(&self) -> f64 {
        self.mass.total()
    }

    fn expand(&self, x: &[f64]) -> Vec<f64> {
        let mut u = self.still.expand(x);
        u.truncate(3 * self.nodes);
        u
    }

    /// Forces on the nodes as forces on the unknowns.
    fn gather(&self, forces: &[f64]) -> Result<Vec<f64>, LoadedError> {
        if forces.len() != 3 * self.nodes {
            return Err(LoadedError::BadInput("the forces on the nodes"));
        }
        let zero = vec![0.0; self.still.size()];
        // Points of joints come after the nodes; nothing pushes them.
        let mut all = vec![0.0; self.still.expand(&zero).len()];
        all[..forces.len()].copy_from_slice(forces);
        Ok(self.still.gather(&all))
    }
}

#[cfg(test)]
#[path = "marching_tests.rs"]
mod tests;
