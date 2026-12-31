// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces of the whole model at given displacements and factors, and
//! their change. Design:
//! `docs/design/nonlinear.md`, "Equations".

use super::bolts::Pulling;
use super::element::{Ask, ElementAnswer};
use super::follower;
use super::joints::{Past, Stiff};
use super::matrix::{Equations, Square};
use super::parallel;
use super::plastic::Memory;
use super::point::PointFault;
use super::rooms;
use super::setup::{freedoms, Ready};
use super::solid::{Sharing, Solid};
use super::swelling::Swelling;
use super::turning::Column;
use super::Law;
use kangal_linsolve::Csr;

/// The factors of the loads and motions at an instant.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Factors {
    pub loads: Vec<f64>,
    pub moved: f64,
    /// The time since the start.
    pub hours: f64,
    /// How far what comes and goes in this leg has come: 1 at its end.
    pub comes: f64,
    /// The part of the overlaps between faces that presses.
    pub eased: f64,
    /// When the stage gives bolts their tension.
    pub pulling: Option<Pulling>,
}

/// What every point of every body remembers.
pub(super) type Memories = Vec<Vec<Memory>>;

/// The energies at an instant.
#[derive(Clone, Debug, Default)]
pub(super) struct Energies {
    /// Kept by elastic strain and the change of volume.
    pub elastic: f64,
    /// For each body the change of it with the free strain of its pieces.
    pub heat: Vec<Vec<f64>>,
}

pub(super) struct Forces {
    /// Of the strained elements against the nodes.
    pub inner: Vec<f64>,
    /// Of the beds on the nodes.
    pub beds: Vec<f64>,
    /// Of contacts, bolts and springs on the nodes.
    pub joints: Vec<f64>,
    /// Of the loads on the nodes.
    pub outer: Vec<f64>,
    /// Of the mass on the nodes: none in a static step.
    pub inertia: Vec<f64>,
    pub matrix: Option<Csr>,
    /// What forces that turn along take off it.
    pub columns: Vec<Column>,
    /// The stiffness times the motion asked for in `forces`.
    pub drag: Vec<f64>,
    pub memories: Memories,
    pub energies: Energies,
    /// The closed rooms, whose stiffness across all their skin is not in
    /// `matrix`; their pushes are in `outer`.
    pub rooms: Vec<rooms::Now>,
}

impl Forces {
    /// What is left over at the freedoms.
    pub fn left(&self) -> Vec<f64> {
        let on = self.outer.iter().zip(&self.beds).zip(&self.joints);
        on.zip(&self.inertia)
            .zip(&self.inner)
            .map(|((((o, b), j), m), i)| o + b + j + m - i)
            .collect()
    }
}

/// A body without forces at an element: it is turned inside out there, or its
/// law gave no answer.
#[derive(Clone, Copy, Debug)]
pub(super) struct Distorted {
    pub body: usize,
    pub element: usize,
    pub fault: Option<PointFault>,
}

/// The fault that decides: one that no shorter step helps, else the step that
/// has to be the shortest; the first of equal ones.
fn worse(was: Option<(usize, PointFault)>, new: (usize, PointFault)) -> (usize, PointFault) {
    match (was, new.1) {
        (None, _) => new,
        (Some((_, PointFault::TooLong(a))), PointFault::TooLong(b)) if b < a => new,
        (Some((_, PointFault::TooLong(_))), PointFault::EndOfData(_) | PointFault::Failed(_)) => {
            new
        }
        (Some(was), _) => was,
    }
}

/// Collects the stiffness, and what it does to a motion `along`.
pub(super) struct Sum<'a> {
    pub ready: &'a Ready<'a>,
    pub equations: &'a Equations,
    pub along: Option<&'a [f64]>,
    pub out: Forces,
}

impl Ready<'_> {
    /// The forces of the loads alone.
    pub fn outer(&self, u: &[f64], factors: &Factors) -> Vec<f64> {
        let mut out = vec![0.0; u.len()];
        self.add_fading(factors, &mut out);
        for (set, factor) in self.sets.iter().zip(&factors.loads) {
            self.add_steady(&set.steady, *factor, factors, &mut out);
            for f in &set.followers {
                let solid = &self.solids[f.solid];
                let factor = factor * self.stand.share(f.solid, factors.comes);
                let own = follower::push(solid, f, factor, u, false);
                let at = freedoms(solid.first, solid.element(f.element));
                for (&i, v) in at.iter().zip(&own.force) {
                    out[i as usize] += v;
                }
            }
            for f in &set.turning {
                let factor = factor * self.stand.share(f.body, factors.comes);
                f.push(u, factor, false, &mut out);
            }
        }
        out
    }

    /// What stands for the things that left, as long as it fades.
    fn add_fading(&self, factors: &Factors, out: &mut [f64]) {
        let left = 1.0 - factors.comes;
        if left != 0.0 {
            let own = out.iter_mut().zip(&self.stand.push);
            own.for_each(|(o, f)| *o += left * f);
        }
    }

    /// Forces that keep their direction; those of bodies that come rise.
    fn add_steady(&self, steady: &[f64], factor: f64, factors: &Factors, out: &mut [f64]) {
        let mut add = |range: std::ops::Range<usize>, factor: f64| {
            let own = out[range.clone()].iter_mut().zip(&steady[range]);
            own.for_each(|(o, f)| *o += factor * f);
        };
        if self.stand.rising.is_empty() {
            return add(0..steady.len(), factor);
        }
        for b in 0..self.solids.len() {
            let share = self.stand.share(b, factors.comes);
            add(self.layout.of_body(b), factor * share);
        }
        add(3 * self.layout.nodes()..steady.len(), factor);
    }

    /// The forces at the displacements `u`, for points that remember
    /// `before` and joints that remember `past`. With `along` also what the
    /// stiffness does to that motion.
    pub fn forces(
        &self,
        u: &[f64],
        factors: &Factors,
        before: &Memories,
        past: &Past,
        ask: Ask,
        along: Option<&[f64]>,
    ) -> Result<Forces, Distorted> {
        let meeting = self.meeting();
        // With `along` every element has to say what it does to that motion.
        let known = (ask.stiffness && along.is_none()).then(|| self.unchanging(ask.large));
        let known = known.flatten();
        let start = || known.cloned().unwrap_or_else(|| meeting.equations.zero());
        let matrix = ask.stiffness.then(start);
        let mut sum = Sum::new(self, &meeting.equations, u.len(), matrix);
        sum.along = along;
        for (b, solid) in self.solids.iter().enumerate() {
            if solid.asleep {
                sum.out.memories.push(before[b].clone());
                sum.out.energies.heat.push(Vec::new());
                continue;
            }
            let swelling = solid
                .swell(u, &self.free_strain(factors, b), ask.large)
                .map_err(|e| Distorted {
                    body: b,
                    element: e.element,
                    fault: None,
                })?;
            let own = Ask {
                stiffness: ask.stiffness && !(known.is_some() && solid.stays()),
                ..ask
            };
            if let Some((element, fault)) = sum.add_solid(solid, u, swelling, &before[b], own) {
                return Err(Distorted {
                    body: b,
                    element,
                    fault: Some(fault),
                });
            }
        }
        sum.add_beds(u);
        sum.add_rests(u, ask.stiffness);
        let how = (factors, ask.stressed);
        sum.out.joints = (self.joints).push(&meeting.touching, u, past, how, &mut |stiff| {
            if !ask.stiffness {
                return;
            }
            match stiff {
                Stiff::Square(s) => sum.add_square(&s),
                Stiff::Block(at, k) => sum.add_matrix(at, k),
            }
        });
        self.add_fading(factors, &mut sum.out.outer);
        for (set, factor) in self.sets.iter().zip(&factors.loads) {
            self.add_steady(&set.steady, *factor, factors, &mut sum.out.outer);
            for f in &set.followers {
                let solid = &self.solids[f.solid];
                let factor = factor * self.stand.share(f.solid, factors.comes);
                let own = follower::push(solid, f, factor, u, ask.stiffness && ask.stressed);
                let at = freedoms(solid.first, solid.element(f.element));
                for (&i, v) in at.iter().zip(&own.force) {
                    sum.out.outer[i as usize] += v;
                }
                if !own.stiffness.is_empty() {
                    sum.add_matrix(&at, &own.stiffness);
                }
            }
            for f in &set.turning {
                let wanted = ask.stiffness && ask.stressed;
                let factor = factor * self.stand.share(f.body, factors.comes);
                let own = f.push(u, factor, wanted, &mut sum.out.outer);
                if wanted {
                    sum.add_matrix(&f.freedoms(), &own.stiffness);
                    own.columns.into_iter().for_each(|c| sum.add_column(c));
                }
            }
        }
        self.add_rooms(&mut sum, u, factors, &past.rooms, ask)?;
        Ok(sum.out)
    }
}

impl<'a> Sum<'a> {
    pub fn new(
        ready: &'a Ready<'a>,
        equations: &'a Equations,
        freedoms: usize,
        matrix: Option<Csr>,
    ) -> Sum<'a> {
        let zero = vec![0.0; freedoms];
        Sum {
            ready,
            equations,
            along: None,
            out: Forces {
                inner: zero.clone(),
                beds: zero.clone(),
                joints: Vec::new(),
                outer: zero.clone(),
                inertia: zero.clone(),
                matrix,
                columns: Vec::new(),
                drag: zero,
                memories: Vec::with_capacity(ready.solids.len()),
                energies: Energies::default(),
                rooms: Vec::new(),
            },
        }
    }

    pub(super) fn add_matrix(&mut self, freedoms: &[u32], k: &[f64]) {
        if let Some(m) = &mut self.out.matrix {
            self.equations.add(m, freedoms, k);
        }
        let Some(along) = self.along else { return };
        let own: Vec<f64> = freedoms.iter().map(|&i| along[i as usize]).collect();
        if own.iter().all(|v| *v == 0.0) {
            return;
        }
        for (&i, row) in freedoms.iter().zip(k.chunks_exact(own.len())) {
            let pull: f64 = row.iter().zip(&own).map(|(k, v)| k * v).sum();
            self.out.drag[i as usize] += pull;
        }
    }

    fn add_column(&mut self, column: Column) {
        if let Some(along) = self.along {
            let of = |(i, v): &(u32, f64)| v * along[*i as usize];
            let part: f64 = column.by.iter().map(of).sum();
            for &(i, v) in &column.out {
                self.out.drag[i as usize] -= part * v;
            }
        }
        self.out.columns.push(column);
    }

    /// Adds the elements of a body. Gives the element whose law could not
    /// answer: of steps that are too long the one that can take the least.
    pub fn add_solid(
        &mut self,
        solid: &Solid,
        u: &[f64],
        swelling: Swelling,
        before: &[Memory],
        ask: Ask,
    ) -> Option<(usize, PointFault)> {
        let mut memories = Vec::with_capacity(before.len());
        let patches = ask.stiffness && solid.any_shares(Sharing::Node);
        let mut around: Vec<Vec<(u32, f64)>> =
            vec![Vec::new(); if patches { solid.mesh.nodes.len() } else { 0 }];
        let mut energy = 0.0;
        let mut heat = swelling.heat.clone();
        let own_volume = matches!(&solid.law, Law::Own(_));
        let mut worst: Option<(usize, PointFault)> = None;
        parallel::in_order(
            solid.elements(),
            |e| solid.answer(e, u, &swelling, before, ask),
            |e, own: ElementAnswer| {
                if let Some(fault) = own.fault {
                    worst = Some(worse(worst, (e, fault)));
                }
                if let (true, Sharing::Point, Some(first)) =
                    (own_volume, solid.sharing(e), solid.piece(e, 0))
                {
                    let count = own.memory.len();
                    heat[first..first + count].copy_from_slice(&own.heat[..count]);
                }
                let at = freedoms(solid.first, solid.element(e));
                for (&i, f) in at.iter().zip(&own.force) {
                    self.out.inner[i as usize] += f;
                }
                memories.extend_from_slice(&own.memory);
                energy += own.energy;
                if ask.stiffness {
                    self.add_matrix(&at, &own.stiffness);
                }
                if patches && solid.sharing(e) == Sharing::Node {
                    for &n in solid.element(e) {
                        let parts = at.iter().zip(&own.swell).map(|(&i, v)| (i, 0.25 * v));
                        around[n as usize].extend(parts);
                    }
                }
            },
        );
        for (terms, &factor) in around.into_iter().zip(&swelling.stiff) {
            self.add_square(&Square { terms, factor });
        }
        self.out.memories.push(memories);
        self.out.energies.elastic += energy + swelling.energy;
        self.out.energies.heat.push(heat);
        worst
    }

    fn add_square(&mut self, square: &Square) {
        if let Some(m) = &mut self.out.matrix {
            self.equations.add_square(m, square);
        }
        let Some(along) = self.along else { return };
        let part: f64 = square
            .terms
            .iter()
            .map(|&(i, v)| v * along[i as usize])
            .sum();
        for &(i, v) in &square.terms {
            self.out.drag[i as usize] += square.factor * part * v;
        }
    }

    /// The beds that only press, as they stand at `u`.
    fn add_rests(&mut self, u: &[f64], stiffness: bool) {
        let ready = self.ready;
        for (body, solid) in ready.study.model.bodies.iter().zip(&ready.solids) {
            let at = |n: u32| -> [f64; 3] {
                let first = 3 * (solid.first + n as usize);
                std::array::from_fn(|k| u[first + k])
            };
            body.rests.pushes(at, stiffness, |face| {
                let at = freedoms(solid.first, face.nodes);
                for (own, f) in at.chunks_exact(3).zip(&face.force) {
                    for (&i, f) in own.iter().zip(f) {
                        self.out.beds[i as usize] += f;
                    }
                }
                if !stiffness {
                    return;
                }
                let count = face.nodes.len();
                let mut k = vec![0.0; 9 * count * count];
                for (pair, block) in face.stiffness.iter().enumerate() {
                    let (a, b) = (3 * (pair / count), 3 * (pair % count));
                    for (i, row) in block.iter().enumerate() {
                        k[3 * count * (a + i) + b..][..3].copy_from_slice(row);
                    }
                }
                self.add_matrix(&at, &k);
            });
        }
    }

    fn add_beds(&mut self, u: &[f64]) {
        let ready = self.ready;
        for (body, solid) in ready.study.model.bodies.iter().zip(&ready.solids) {
            for (a, b, k) in &body.beds.terms {
                let at = freedoms(solid.first, &[*a, *b]);
                let mut block = [0.0; 36];
                for i in 0..3 {
                    for j in 0..3 {
                        // A term stands for one of the two halves.
                        block[6 * i + 3 + j] += 0.5 * k[i][j];
                        block[6 * (3 + j) + i] += 0.5 * k[i][j];
                        self.out.beds[at[i] as usize] -= k[i][j] * u[at[3 + j] as usize];
                    }
                }
                self.add_matrix(&at, &block);
            }
        }
    }
}
