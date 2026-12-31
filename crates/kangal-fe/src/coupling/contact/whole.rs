// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps of a contact on all unknowns, without any full matrix: what the
//! nodes that touch add to the stiffness is as sparse as the bodies. The
//! sparse factor of one step serves the next ones, while conjugate gradients
//! make up for what changed; when that has cost as much as a factor, a new
//! one is made. Design: `docs/design/mesh-connections.md`, "Contact".

use super::bodies::{add, dot, numbers, size, spread, Bodies, Step};
use super::lines::{Lines, Loosened};
use super::touching::Touching;
use kangal_linsolve::{pcg_with, Analysis, Cholesky, Csr, Operator, Preconditioner, SolveError};

/// Relative remainder of the solution of a step. The next step takes the rest
/// along.
const TOLERANCE: f64 = 1e-6;
/// The most iterations of one step before a new factor is made.
const MOST: usize = 60;
/// Iterations with a factor just made: more only show that rounding is all
/// that is left.
const FRESH: usize = 10;

pub(crate) struct Whole<'a> {
    nodes: &'a [Lines],
    first: Vec<usize>,
    loosened: &'a [Loosened],
    stiffness: Csr,
    touching: Touching,
    analysis: Analysis,
    factor: Option<Kept>,
    stopped: &'a dyn Fn() -> bool,
    loose: bool,
    /// Of the steps: the forces that were not in balance before them, and how
    /// far the unknowns and the lines moved.
    before: Vec<f64>,
    q: Vec<f64>,
    moved: Vec<f64>,
    /// The forces on the unknowns that are not in balance now.
    left: Vec<f64>,
}

/// A factor and the iterations made with it.
struct Kept {
    factor: Cholesky,
    spent: usize,
}

/// The stiffness of the bodies and the nodes as they touch now.
struct Tangent<'a> {
    bodies: &'a Whole<'a>,
    nodes: &'a [[f64; 4]],
}

impl Operator for Tangent<'_> {
    fn size(&self) -> usize {
        self.bodies.stiffness.nrows
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        self.bodies.multiply(x, y);
        for (l, k) in self.bodies.nodes.iter().zip(self.nodes) {
            if k[0] != 0.0 {
                l.across.add_to(l.area * k[0] * l.across.of(x), y);
            }
            let Some([a, b]) = &l.along else { continue };
            if k[1] != 0.0 || k[2] != 0.0 || k[3] != 0.0 {
                let (u, v) = (a.of(x), b.of(x));
                a.add_to(l.area * (k[1] * u + k[2] * v), y);
                b.add_to(l.area * (k[2] * u + k[3] * v), y);
            }
        }
    }
}

impl Preconditioner for Kept {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        let solved = self.factor.solve(r).expect("one size");
        z.copy_from_slice(&solved);
    }
}

impl<'a> Whole<'a> {
    pub fn new(
        stiffness: Csr,
        nodes: &'a [Lines],
        loosened: &'a [Loosened],
        memory: usize,
        stopped: &'a dyn Fn() -> bool,
    ) -> Result<Self, SolveError> {
        let touching = Touching::new(nodes, loosened, stiffness.nrows);
        let none = vec![[0.0; 4]; nodes.len()];
        let analysis = Analysis::of(&touching.added_to(&stiffness, &none, false))?;
        if analysis.bytes() > memory {
            return Err(SolveError::TooLarge(analysis.bytes()));
        }
        Ok(Whole {
            nodes,
            first: numbers(nodes),
            loosened,
            stiffness,
            touching,
            analysis,
            factor: None,
            stopped,
            loose: false,
            before: Vec::new(),
            q: Vec::new(),
            moved: Vec::new(),
            left: Vec::new(),
        })
    }

    /// `y` = the stiffness of the bodies in this phase times `x`.
    fn multiply(&self, x: &[f64], y: &mut [f64]) {
        self.stiffness.matvec(x, y);
        if self.loose {
            for l in self.loosened {
                l.line.add_to(-l.stiffness * l.line.of(x), y);
            }
        }
    }

    fn along_lines(&self, q: &[f64]) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.first[self.nodes.len()]);
        for l in self.nodes {
            out.push(l.across.of(q));
            out.extend(l.along.iter().flatten().map(|a| a.of(q)));
        }
        out
    }

    fn solve(&mut self, nodes: &[[f64; 4]]) -> Result<Vec<f64>, SolveError> {
        let tangent = Tangent {
            bodies: self,
            nodes,
        };
        let by = |kept: &Kept, most: usize| {
            pcg_with(&tangent, kept, &self.left, TOLERANCE, most, self.stopped)
        };
        if let Some(kept) = &self.factor {
            let worth = self.analysis.worth();
            if kept.spent < worth {
                match by(kept, MOST.min(worth)) {
                    Ok(found) => {
                        let spent = found.iterations;
                        self.factor.iter_mut().for_each(|k| k.spent += spent);
                        return Ok(found.x);
                    }
                    Err(SolveError::Stopped) => return Err(SolveError::Stopped),
                    Err(_) => {}
                }
            }
        }
        // Frees the old one first.
        self.factor = None;
        let now = (self.touching).added_to(&self.stiffness, nodes, self.loose);
        let factor = self.analysis.factor(&now, self.stopped)?;
        drop(now);
        let kept = Kept { factor, spent: 0 };
        let tangent = Tangent {
            bodies: self,
            nodes,
        };
        let found = pcg_with(&tangent, &kept, &self.left, TOLERANCE, FRESH, self.stopped);
        let x = match found {
            Ok(found) => found.x,
            Err(SolveError::Stopped) => return Err(SolveError::Stopped),
            // A body that hardly anything holds: rounding is large, and the
            // next step goes on from there.
            Err(_) => kept.factor.solve(&self.left)?,
        };
        self.factor = Some(kept);
        Ok(x)
    }
}

impl Bodies for Whole<'_> {
    fn nodes(&self) -> &[Lines] {
        self.nodes
    }

    fn first(&self) -> &[usize] {
        &self.first
    }

    fn size(&self) -> usize {
        self.stiffness.nrows
    }

    fn begin(&mut self, loose: bool) -> Result<(), SolveError> {
        self.loose = loose;
        Ok(())
    }

    fn product(&self, q: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; q.len()];
        self.multiply(q, &mut out);
        out
    }

    fn magnitude(&self, q: &[f64]) -> f64 {
        self.stiffness.largest_row_magnitude(q)
    }

    fn place(&mut self, left: Vec<f64>) -> Result<(), SolveError> {
        self.before = left;
        self.q = vec![0.0; self.size()];
        self.moved = vec![0.0; self.first[self.nodes.len()]];
        Ok(())
    }

    fn moved(&self) -> &[f64] {
        &self.moved
    }

    fn left(&mut self, change: &[f64]) -> f64 {
        let mut left = self.product(&self.q);
        left.iter_mut()
            .zip(&self.before)
            .for_each(|(k, f)| *k = f - *k);
        spread(self.nodes, &self.first, change, &mut left);
        self.left = left;
        size(&self.left)
    }

    fn rounding(&self) -> f64 {
        f64::EPSILON * 4.0 * (self.size() as f64).sqrt() * self.magnitude(&self.q)
    }

    fn step(&mut self, nodes: Vec<[f64; 4]>) -> Result<Step, SolveError> {
        let whole = self.solve(&nodes)?;
        let against = self.product(&whole);
        Ok(Step {
            motion: self.along_lines(&whole),
            work: dot(&self.left, &whole),
            energy: dot(&against, &whole),
            whole,
        })
    }

    fn take(&mut self, step: &Step, part: f64) {
        add(&mut self.q, part, &step.whole);
        add(&mut self.moved, part, &step.motion);
    }

    fn follow(&self, _: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(self.q.clone())
    }
}
