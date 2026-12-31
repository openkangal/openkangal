// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces of the strained elements on their nodes, with the viscosity
//! that smooths the front of a wave. Design: `docs/design/impact.md`,
//! "Elements".

use crate::bodies::{Bodies, Cell, Solid, State};
use crate::parallel;
use crate::vec3::V3;
use kangal_fe::nonlinear::{Sharing, MOST_POINTS};

/// Room for the forces of every element, body by body.
pub(crate) struct Inner {
    threads: usize,
    viscosity: [f64; 2],
    forces: Vec<Vec<f64>>,
    /// Numbers for the forces of each element, by body.
    sizes: Vec<usize>,
    /// The ratio of the volumes of each element that shares it at its nodes.
    ratios: Vec<Vec<f64>>,
    /// Undeformed volumes, a quarter of every such whole element at each node.
    shares: Vec<Vec<f64>>,
    /// The ratio of the volumes at each node.
    swelled: Vec<Vec<f64>>,
}

/// The change of the volume, shared among elements at nodes.
struct Shared {
    /// Mean stress at the nodes.
    mean: Vec<f64>,
    energy: f64,
}

/// What a body told as a whole.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Told {
    /// The elastic energy of whole elements.
    pub elastic: f64,
    /// What the viscosity took in this step.
    pub smoothed: f64,
}

/// Below this part of its volume an element is crushed.
pub(crate) const CRUSHED: f64 = 0.02;

impl Inner {
    pub fn new(bodies: &Bodies, state: &State, threads: usize, viscosity: [f64; 2]) -> Inner {
        let mut out = Inner {
            threads,
            viscosity,
            forces: Vec::new(),
            sizes: Vec::new(),
            ratios: Vec::new(),
            shares: Vec::new(),
            swelled: Vec::new(),
        };
        for (solid, cells) in bodies.solids.iter().zip(&state.cells) {
            let nodes = (0..cells.len()).map(|e| solid.particles.element(e).len());
            let size = 3 * nodes.max().unwrap_or(0);
            out.sizes.push(size);
            out.forces.push(vec![0.0; size * cells.len()]);
            let shared = solid.any_at_nodes();
            let count = if shared { cells.len() } else { 0 };
            out.ratios.push(vec![1.0; count]);
            let nodes = if shared { solid.nodes } else { 0 };
            let mut own = vec![0.0; nodes];
            for e in (0..cells.len()).filter(|&e| solid.at_nodes(e)) {
                for &n in solid.particles.element(e) {
                    own[n as usize] += 0.25 * solid.volume(e);
                }
            }
            out.shares.push(own);
            out.swelled.push(vec![1.0; nodes]);
        }
        out
    }

    /// Takes the volumes again after elements broke, and gives the energy of
    /// the volume that went with them. The elements around a node differ in
    /// their change of volume, only their mean is held; without some of them
    /// the mean of the others would jump and set free energy that was never
    /// there. So the ratio at the node goes on from where it was.
    pub fn reshare(&mut self, bodies: &Bodies, state: &mut State) -> f64 {
        let mut gone = 0.0;
        for (b, solid) in bodies.solids.iter().enumerate() {
            if !solid.any_at_nodes() {
                continue;
            }
            // Undeformed and present.
            let mut left = vec![[0.0; 2]; solid.nodes];
            let whole = state.cells[b].iter().enumerate().filter(|c| c.1.whole);
            for (e, _) in whole.filter(|c| solid.at_nodes(c.0)) {
                let volume = 0.25 * solid.volume(e);
                for &n in solid.particles.element(e) {
                    left[n as usize][0] += volume;
                    left[n as usize][1] += volume * self.ratios[b][e];
                }
            }
            for (n, [whole, now]) in left.into_iter().enumerate() {
                let share = &mut self.shares[b][n];
                if whole == *share {
                    continue;
                }
                let swelled = self.swelled[b][n];
                gone += (*share - whole) * solid.particles.mean(swelled).1;
                if now > 0.0 {
                    state.kept[solid.first + n] = swelled * whole / now;
                }
                *share = whole;
            }
        }
        gone
    }

    /// Takes the forces of all elements off `force` (one per node), for the
    /// step of length `step` that led here.
    pub fn take(
        &mut self,
        bodies: &Bodies,
        state: &mut State,
        time: f64,
        step: f64,
        force: &mut [V3],
    ) -> Vec<Told> {
        let mut told = Vec::with_capacity(bodies.solids.len());
        for (b, solid) in bodies.solids.iter().enumerate() {
            if solid.rigid {
                told.push(Told::default());
                continue;
            }
            let (u, cells) = (&state.u, &mut state.cells[b]);
            let shared = self.share(b, solid, (u, &state.kept), cells);
            let answer = Answer {
                solid,
                u,
                shared: shared.as_ref(),
                ratios: &self.ratios[b],
                viscosity: self.viscosity,
                time,
                step,
            };
            let size = self.sizes[b];
            let lists = (&mut self.forces[b][..], &mut cells[..]);
            parallel::each(self.threads, lists, [size, 1], |e, force, cell| {
                answer.element(e, force, &mut cell[0]);
            });
            let mut own = Told {
                elastic: shared.map_or(0.0, |s| s.energy),
                smoothed: 0.0,
            };
            for (e, cell) in cells.iter().enumerate().filter(|c| c.1.whole) {
                own.elastic += cell.elastic;
                own.smoothed += cell.smoothed;
                let forces = self.forces[b][size * e..][..size].chunks_exact(3);
                for (&n, f) in solid.particles.element(e).iter().zip(forces) {
                    let at = &mut force[solid.first + n as usize];
                    at.iter_mut().zip(f).for_each(|(a, f)| *a -= f);
                }
            }
            told.push(own);
        }
        told
    }

    /// The change of volume at the nodes, for bodies that share it there.
    fn share(
        &mut self,
        b: usize,
        solid: &Solid,
        (u, kept): (&[V3], &[f64]),
        cells: &[Cell],
    ) -> Option<Shared> {
        if !solid.any_at_nodes() {
            return None;
        }
        let mut nothing = vec![(); cells.len()];
        let lists = (&mut self.ratios[b][..], &mut nothing[..]);
        parallel::each(self.threads, lists, [1, 1], |e, ratios, _| {
            if cells[e].whole && solid.at_nodes(e) {
                ratios[0] = solid.particles.ratios(e, &solid.moved(u, e))[0];
            }
        });
        let mut now = vec![0.0; solid.nodes];
        let whole = cells.iter().enumerate().filter(|c| c.1.whole);
        for (e, _) in whole.filter(|c| solid.at_nodes(c.0)) {
            let volume = 0.25 * solid.volume(e) * self.ratios[b][e];
            for &n in solid.particles.element(e) {
                now[n as usize] += volume;
            }
        }
        let mut energy = 0.0;
        let known = self.shares[b].iter().zip(&mut self.swelled[b]);
        for ((now, kept), (&whole, swelled)) in now.iter_mut().zip(&kept[solid.first..]).zip(known)
        {
            *now = if whole > 0.0 {
                *swelled = (kept * *now / whole).max(CRUSHED);
                let (mean, own) = solid.particles.mean(*swelled);
                energy += whole * own;
                // The slope of the energy by the volume.
                kept * mean
            } else {
                0.0
            };
        }
        Some(Shared { mean: now, energy })
    }
}

/// What an element needs to answer.
struct Answer<'a> {
    solid: &'a Solid,
    u: &'a [V3],
    shared: Option<&'a Shared>,
    ratios: &'a [f64],
    viscosity: [f64; 2],
    time: f64,
    step: f64,
}

impl Answer<'_> {
    fn element(&self, e: usize, force: &mut [f64], cell: &mut Cell) {
        force.fill(0.0);
        if !cell.whole {
            return;
        }
        let own = &self.solid.particles;
        let moved = self.solid.moved(self.u, e);
        let ratios = match self.solid.at_nodes(e) {
            true => [self.ratios[e]; MOST_POINTS],
            false => own.ratios(e, &moved),
        };
        let volume = self.solid.volume(e);
        let (mut mean, mut energy, ratio) = self.mean(e, &ratios, volume);
        let apart = own.apart(e, &ratios, &cell.memory);
        if let Some(apart) = &apart {
            for (p, mean) in mean.iter_mut().enumerate().take(own.points(e)) {
                *mean += apart.mean(p);
                energy += own.point(e, p).0 * apart.energy(p);
            }
        }
        // The least of its points says whether it is crushed.
        let least = ratios[..own.points(e)]
            .iter()
            .copied()
            .fold(ratio, f64::min);
        let smooth = self.smoothing(e, ratio, cell.ratio);
        mean.iter_mut().for_each(|m| *m += smooth[0]);
        // The stress acts over half of the step that led here and half of the
        // next one, so the stresses at both ends share the work of a step.
        cell.smoothed = 0.5 * (cell.viscous + smooth[0]) * (ratio - cell.ratio) * volume;
        cell.viscous = smooth[0];
        cell.ratio = if least > CRUSHED { ratio } else { least };
        if least <= CRUSHED {
            // The forces of a crushed element have no meaning; the run ends or
            // takes it out.
            return;
        }
        cell.smoothing = smooth[0] * smooth[1] * ratio * volume;
        cell.answered = own.answer(e, &moved, (&mean, self.step), &mut cell.memory, force);
        if let Some(apart) = &apart {
            own.settle(apart, &mut cell.memory);
        }
        cell.elastic = cell.answered.energy + energy;
        if cell.answered.mises > cell.most[0] {
            cell.most = [cell.answered.mises, self.time];
        }
    }

    /// The mean stress at the points, the energy of the volume (none when it
    /// is counted at the nodes) and the ratio of the volumes.
    fn mean(
        &self,
        e: usize,
        ratios: &[f64; MOST_POINTS],
        volume: f64,
    ) -> ([f64; MOST_POINTS], f64, f64) {
        let own = &self.solid.particles;
        let points = own.points(e);
        let parts = (0..points).map(|p| own.point(e, p).0 * ratios[p]);
        let ratio = parts.sum::<f64>() / volume;
        if let (Some(shared), true) = (self.shared, self.solid.at_nodes(e)) {
            let nodes = own.element(e).iter();
            let mean = nodes.map(|&n| shared.mean[n as usize]).sum::<f64>() / 4.0;
            return ([mean; MOST_POINTS], 0.0, ratio);
        }
        if own.sharing(e) == Sharing::Element {
            let (mean, energy) = own.mean(ratio.max(CRUSHED));
            return ([mean; MOST_POINTS], volume * energy, ratio);
        }
        let (mut out, mut energy) = ([0.0; MOST_POINTS], 0.0);
        for p in 0..points {
            let (mean, one) = own.mean(ratios[p].max(CRUSHED));
            out[p] = mean;
            energy += own.point(e, p).0 * one;
        }
        (out, energy, ratio)
    }

    /// The mean stress of the viscosity and the rate at which the volume
    /// changes. Von Neumann and Richtmyer 1950, with a linear part.
    fn smoothing(&self, e: usize, ratio: f64, before: f64) -> [f64; 2] {
        if self.step <= 0.0 || ratio <= CRUSHED {
            return [0.0; 2];
        }
        let rate = (ratio - before) / (ratio * self.step);
        let (density, length) = (self.solid.density / ratio, self.solid.length(e));
        let [linear, square] = self.viscosity;
        let mut out = linear * density * self.solid.sound * length * rate;
        if rate < 0.0 {
            out -= density * (square * length * rate).powi(2);
        }
        [out, rate]
    }
}
