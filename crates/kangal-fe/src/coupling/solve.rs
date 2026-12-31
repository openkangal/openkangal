// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solves an assembled model: at once when nothing can part, else in the
//! steps of `contact/`. Design: `docs/design/mesh-connections.md`.

use super::assemble::System;
use super::contact::{
    self, outcome, size, Between, Bodies, Bonding, Condensed, ContactPlan, Line, Loosened, Outcome,
    Phase, Settler, Whole,
};
use super::dense;
use super::error::CouplingError;
use super::model::Model;
use super::reduced::Reduced;
use super::results::ModelSolution;
use crate::conditions::{settle, Rests};
use crate::load_vector;
use kangal_linsolve::{never, Analysis, Cholesky, Coo, Csr, SolveError};
use std::collections::BTreeSet;

/// Below this ratio of stiffness to the stiffness of single freedoms a
/// motion is not held; rounding leaves about 1e-16.
const NOT_HELD: f64 = 1e-13;

/// Contacts with more lines are solved on all unknowns: from about here on a
/// full matrix between the lines takes longer, and its memory soon has no
/// limit.
const FULL_LINES: usize = 14_000;

/// What a solution may take, and who may stop it.
#[derive(Clone, Copy)]
pub struct ModelOptions<'a> {
    /// The largest factor, in bytes; a larger one is refused
    /// (`SolveError::TooLarge`).
    pub memory: usize,
    /// Parabolic meshes with more nodes in all are solved by iteration,
    /// unless faces can part.
    pub direct_nodes: usize,
    /// Asked often; `true` ends the solution with `SolveError::Stopped`.
    pub stopped: &'a dyn Fn() -> bool,
}

impl Default for ModelOptions<'_> {
    fn default() -> Self {
        ModelOptions {
            memory: usize::MAX,
            direct_nodes: usize::MAX,
            stopped: &never,
        }
    }
}

/// The displacements of a model and the forces that go with them.
pub(super) struct Found {
    /// All freedoms.
    pub u: Vec<f64>,
    /// The loads with the forces that stand for preloads and contacts.
    pub load: Vec<f64>,
    /// The force taken off each bolt by its free length.
    pub slack: Vec<f64>,
    pub plans: Vec<ContactPlan>,
    pub outcomes: Vec<Outcome>,
    /// Of each contact: what became of its glue.
    pub bondings: Vec<Option<Bonding>>,
    pub steps: usize,
}

impl Model {
    /// Static solution of the whole model.
    pub fn solve(&self) -> Result<ModelSolution, CouplingError> {
        self.solve_with(&ModelOptions::default(), &mut |_| true)
    }

    /// [`Model::solve`] within `options`. When faces can part, `step` is told
    /// the number of each step; `false` ends the solution.
    pub fn solve_with(
        &self,
        options: &ModelOptions,
        step: &mut dyn FnMut(usize) -> bool,
    ) -> Result<ModelSolution, CouplingError> {
        if self.bodies.iter().any(|b| !b.rests.is_empty()) {
            return self.solve_resting(options, step);
        }
        self.solve_by(options, FULL_LINES, step)
    }

    /// Solves in rounds, since beds can let go.
    fn solve_resting(
        &self,
        options: &ModelOptions,
        step: &mut dyn FnMut(usize) -> bool,
    ) -> Result<ModelSolution, CouplingError> {
        let mut now = self.clone();
        let mut acting = 0.0;
        for body in &mut now.bodies {
            let nodes = body.mesh.nodes.len();
            (body.rests.check_nodes(nodes)).map_err(|error| CouplingError::Support {
                body: body.name.clone(),
                error,
            })?;
            body.rests = Rests::default();
            let load = load_vector(&body.mesh, &body.problem);
            acting += size(&load.map_err(|error| CouplingError::Engine {
                body: body.name.clone(),
                error,
            })?);
        }
        acting += self.points.iter().map(|p| size(&p.force)).sum::<f64>();
        acting += self.bolts.iter().filter_map(|b| b.preload).sum::<f64>();
        let rests: Vec<&Rests> = self.bodies.iter().map(|b| &b.rests).collect();
        settle(
            &rests,
            self.contacts.is_empty(),
            acting,
            |springs| {
                for ((body, own), more) in now.bodies.iter_mut().zip(&self.bodies).zip(springs) {
                    body.beds = own.beds.clone();
                    body.beds.add(more);
                }
                now.solve_by(options, FULL_LINES, step)
            },
            |why| {
                matches!(
                    why,
                    CouplingError::Loose(_) | CouplingError::Solve(SolveError::NotPositiveDefinite)
                )
            },
            |s: &ModelSolution, b, n| {
                let u = &s.bodies[b].solution.displacement;
                std::array::from_fn(|k| u[3 * n as usize + k])
            },
        )
    }

    /// [`Model::solve_with`], with a full matrix between the lines of the
    /// contacts up to `full_lines` of them.
    pub(super) fn solve_by(
        &self,
        options: &ModelOptions,
        full_lines: usize,
        step: &mut dyn FnMut(usize) -> bool,
    ) -> Result<ModelSolution, CouplingError> {
        let system = self.assemble_with(options.stopped)?;
        let found = if self.contacts.is_empty() {
            self.at_once(&system, options)?
        } else {
            self.in_steps(&system, options, full_lines, step)?
        };
        self.results(system, found)
    }

    /// The solution when every joint holds as it is.
    fn at_once(&self, system: &System, options: &ModelOptions) -> Result<Found, CouplingError> {
        let t = &system.transform;
        let reduced = t.reduce_matrix(&system.stiffness);
        let mut load = system.load.clone();
        let mut slack = vec![0.0; self.bolts.len()];
        if t.free.is_empty() {
            return Ok(Found {
                u: t.expand(&[]),
                load,
                slack,
                plans: Vec::new(),
                outcomes: Vec::new(),
                bondings: Vec::new(),
                steps: 1,
            });
        }
        let solver = Reduced::new(&reduced, system, options, || {
            factorise(&reduced, system, options)
        })?;

        // Preload: the free length of each bolt is chosen so that, with
        // nothing but the preloads acting, each tension is the asked one.
        // Loads then act on bolts that keep this length.
        let tight: Vec<(usize, f64)> = self
            .bolts
            .iter()
            .enumerate()
            .filter_map(|(i, b)| Some((i, b.preload?)))
            .collect();
        let n = tight.len();
        let mut sides = vec![t.reduce_vector(&system.stiffness, &load)];
        for &(i, _) in &tight {
            let mut unit = vec![0.0; load.len()];
            self.add_stretch(system, i, 1.0, &mut unit);
            sides.push(t.gather(&unit));
        }
        let mut solved = solver.solve_all(&sides, options.stopped)?;
        let change: Vec<Vec<f64>> = (solved.drain(1..)).map(|q| t.expand_change(&q)).collect();
        let mut u = t.expand(&solved[0]);
        let mut tension = vec![0.0; n * n];
        for (r, &(i, _)) in tight.iter().enumerate() {
            for (c, du) in change.iter().enumerate() {
                let own = if r == c { 1.0 } else { 0.0 };
                tension[r * n + c] = system.beams[i].axial * self.stretch(system, i, du) - own;
            }
            // Without anything to press on, shortening gives no tension.
            if tension[r * n + r].abs() < 1e-9 {
                return Err(CouplingError::PreloadNotHeld(self.bolts[i].name.clone()));
            }
        }
        let wanted = tight.iter().map(|x| x.1).collect();
        let found = dense::solve(tension, wanted, n, 1e-10).ok_or_else(|| {
            let names: Vec<&str> = tight
                .iter()
                .map(|x| self.bolts[x.0].name.as_str())
                .collect();
            CouplingError::PreloadNotHeld(names.join(", "))
        })?;
        for ((&(i, _), &p), du) in tight.iter().zip(&found).zip(&change) {
            slack[i] = p;
            self.add_stretch(system, i, p, &mut load);
            for (x, d) in u.iter_mut().zip(du) {
                *x += p * d;
            }
        }
        Ok(Found {
            u,
            load,
            slack,
            plans: Vec::new(),
            outcomes: Vec::new(),
            bondings: Vec::new(),
            steps: 1,
        })
    }

    /// The solution when faces can part: first the bolts are tightened with
    /// no load acting, then everything acts and the bolts keep their length.
    fn in_steps(
        &self,
        system: &System,
        options: &ModelOptions,
        full_lines: usize,
        step: &mut dyn FnMut(usize) -> bool,
    ) -> Result<Found, CouplingError> {
        let t = &system.transform;
        if let Some(c) = (self.contacts.iter()).find(|c| c.wear.is_some() || c.fluid.is_some()) {
            return Err(CouplingError::BadReference(format!(
                "outside a nonlinear study the wear or the fluid of {}",
                c.name
            )));
        }
        let plans = self.plan_contacts(system, &self.young())?;
        let lines = contact::lines(&plans, t);
        let reduced = t.reduce_matrix(&system.stiffness);
        let (tension, loosened) = self.tightening(system);
        let count: usize = lines
            .iter()
            .map(|l| if l.along.is_some() { 3 } else { 1 })
            .sum();
        let (memory, stopped) = (options.memory, options.stopped);
        let bodies: Box<dyn Bodies + '_> = if count <= full_lines {
            let grounds = self.grounds(system, &reduced);
            let own = Condensed::new(reduced, &lines, &loosened, grounds, memory, stopped)?;
            Box::new(Between::new(own, stopped))
        } else {
            Box::new(Whole::new(reduced, &lines, &loosened, memory, stopped)?)
        };
        let mut settler = Settler::new(&plans, bodies);
        let mut slack = vec![0.0; self.bolts.len()];
        if self.bolts.iter().any(|b| b.preload.is_some()) {
            let tightening = Phase {
                acting: size(&tension),
                load: tension,
                enforced: false,
                loose: true,
            };
            settler.run(&tightening, step)?;
            let u = t.expand_change(&settler.q);
            for (i, bolt) in self.bolts.iter().enumerate() {
                let Some(preload) = bolt.preload else {
                    continue;
                };
                let stretch = self.stretch(system, i, &u);
                // Only the weak springs of floating bodies let go so far.
                if !(stretch.abs() < system.beams[i].length) {
                    return Err(CouplingError::PreloadNotHeld(bolt.name.clone()));
                }
                slack[i] = system.beams[i].axial * stretch - preload;
            }
        }
        let mut load = system.load.clone();
        for (i, s) in slack.iter().enumerate() {
            self.add_stretch(system, i, *s, &mut load);
        }
        let all = Phase {
            acting: size(&t.gather(&load)),
            load: t.reduce_vector(&system.stiffness, &load),
            enforced: true,
            loose: false,
        };
        settler.run(&all, step)?;
        let u = t.expand(&settler.q);
        let mut states = settler.ended().iter().copied();
        let mut outcomes = Vec::with_capacity(plans.len());
        for plan in &plans {
            let own: Vec<_> = states.by_ref().take(plan.nodes.len()).collect();
            let end = outcome(plan, &own);
            for (n, f) in &end.forces {
                for (k, f) in f.iter().enumerate() {
                    load[3 * n + k] += f;
                }
            }
            outcomes.push(end);
        }
        let (steps, bondings) = (settler.steps, settler.bondings());
        drop(settler);
        Ok(Found {
            u,
            load,
            slack,
            plans,
            outcomes,
            bondings,
            steps,
        })
    }

    /// Springs that hold the bodies a contact may be all that holds, while
    /// their stiffness is reduced.
    fn grounds(&self, system: &System, reduced: &Csr) -> contact::Grounds {
        let touching = self
            .contacts
            .iter()
            .flat_map(|c| [c.first.body, c.second.body]);
        let touching: BTreeSet<usize> = touching.collect();
        let bodies = (0..self.bodies.len())
            .filter(|b| self.bodies[*b].floats || touching.contains(b))
            .map(|b| (&system.meshes[b], system.layout.first_node[b]));
        contact::grounds(bodies, &system.transform.free, reduced)
    }

    /// Young's modulus of each body.
    fn young(&self) -> Vec<f64> {
        let own = self.bodies.iter();
        own.map(|b| b.problem.material.e).collect()
    }

    /// `young` is that of each body, which sets how firm the faces are.
    pub(crate) fn plan_contacts(
        &self,
        system: &System,
        young: &[f64],
    ) -> Result<Vec<ContactPlan>, CouplingError> {
        let plan = |c: &contact::Contact| {
            let faces = [&c.first, &c.second];
            let ([a, b], offsets) = self.facing(faces, &system.layout, &system.meshes)?;
            let young = faces.map(|f| young[f.body]);
            if c.itself {
                let mesh = &system.meshes[c.first.body];
                let place = |n: u32| mesh.nodes[n as usize - offsets[0]];
                return contact::plan_own(c, &a, offsets[0], &place, young[0], None);
            }
            contact::plan(c, [&a, &b], offsets, young)
        };
        self.contacts.iter().map(plan).collect()
    }

    /// Every bolt with a preload pulls with it, whatever its length: the
    /// forces, and the stiffness that does not act meanwhile.
    fn tightening(&self, system: &System) -> (Vec<f64>, Vec<Loosened>) {
        let t = &system.transform;
        let mut load = vec![0.0; system.load.len()];
        let mut loosened = Vec::new();
        for (i, bolt) in self.bolts.iter().enumerate() {
            let Some(preload) = bolt.preload else {
                continue;
            };
            self.add_stretch(system, i, -preload, &mut load);
            let mut unit = vec![0.0; load.len()];
            self.add_stretch(system, i, 1.0, &mut unit);
            let terms = (0u32..).zip(t.gather(&unit)).filter(|x| x.1 != 0.0);
            loosened.push(Loosened {
                line: Line {
                    terms: terms.collect(),
                    constant: 0.0,
                },
                stiffness: system.beams[i].axial,
            });
        }
        (t.gather(&load), loosened)
    }

    /// Adds a pair of forces that lengthens bolt `i`.
    fn add_stretch(&self, system: &System, i: usize, force: f64, load: &mut [f64]) {
        for (k, a) in system.beams[i].stretch().into_iter().enumerate() {
            load[system.layout.of_point(self.bolts[i].ends[k / 6]) + k % 6] += force * a;
        }
    }

    pub(super) fn ends_of(&self, system: &System, i: usize, u: &[f64]) -> [f64; 12] {
        std::array::from_fn(|k| u[system.layout.of_point(self.bolts[i].ends[k / 6]) + k % 6])
    }

    fn stretch(&self, system: &System, i: usize, u: &[f64]) -> f64 {
        let ends = self.ends_of(system, i, u);
        let a = system.beams[i].stretch();
        a.iter().zip(ends).map(|(a, u)| a * u).sum()
    }
}

/// Factorises the reduced stiffness, or says what is not held.
fn factorise(k: &Csr, system: &System, options: &ModelOptions) -> Result<Cholesky, CouplingError> {
    let free = &system.transform.free;
    let diagonal = k.diagonal();
    if let Some(i) = diagonal.iter().position(|d| *d == 0.0) {
        return Err(CouplingError::NoStiffness(
            system.layout.owner(free[i]).into(),
        ));
    }
    if diagonal.iter().any(|d| !d.is_finite()) {
        return Err(CouplingError::Solve(SolveError::BadDiagonal));
    }
    let named = |i: usize| CouplingError::Loose(system.layout.owner(free[i]).into());
    let analysis = Analysis::of(k)?;
    if analysis.bytes() > options.memory {
        return Err(SolveError::TooLarge(analysis.bytes()).into());
    }
    match analysis.factor(k, options.stopped) {
        Ok(factor) => {
            let (ratio, at) = softest(&factor, &diagonal)?;
            // No number is not held either.
            if !(ratio >= NOT_HELD) {
                return Err(named(at));
            }
            Ok(factor)
        }
        Err(SolveError::NotPositiveDefinite) => {
            // A little stiffness everywhere makes it solvable; what then
            // moves most is what was not held.
            let mut shifted = Coo::new(k.nrows, k.ncols);
            for r in 0..k.nrows {
                for p in k.indptr[r]..k.indptr[r + 1] {
                    shifted.push(r, k.indices[p] as usize, k.vals[p]);
                }
                shifted.push(r, r, 1e-9 * diagonal[r].abs());
            }
            // The diagonal was there before, so the structure is the same.
            let factor = analysis.factor(&shifted.to_csr(), options.stopped)?;
            Err(named(softest(&factor, &diagonal)?.1))
        }
        Err(e) => Err(e.into()),
    }
}

/// One step of inverse iteration from an uneven start: the stiffness of
/// the softest motion against the diagonal, and the freedom moving most.
fn softest(factor: &Cholesky, diagonal: &[f64]) -> Result<(f64, usize), SolveError> {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let start: Vec<f64> = diagonal
        .iter()
        .map(|d| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            d.abs().sqrt() * ((seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5)
        })
        .collect();
    let y = factor.solve(&start)?;
    let energy: f64 = y.iter().zip(&start).map(|(a, b)| a * b).sum();
    if let Some(at) = y.iter().position(|y| !y.is_finite()) {
        return Ok((0.0, at));
    }
    let mut weight = 0.0;
    let mut most = (0.0, 0);
    for (i, (y, d)) in y.iter().zip(diagonal).enumerate() {
        let part = y * y * d.abs();
        weight += part;
        if part > most.0 {
            most = (part, i);
        }
    }
    // A motion too large to measure is not held.
    let ratio = if weight.is_finite() && weight > 0.0 {
        energy.abs() / weight
    } else {
        0.0
    };
    Ok((ratio, most.1))
}
