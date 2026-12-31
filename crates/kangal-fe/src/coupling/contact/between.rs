// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps of a contact on the lines alone, with the full stiffness
//! between them. Design: `docs/design/mesh-connections.md`, "Contact".

use super::bodies::{add, dot, size, spread, Bodies, Step};
use super::condensed::{Condensed, Stage, Start};
use super::lines::Lines;
use super::newton::Newton;
use kangal_linsolve::{dense_product, SolveError};

pub(crate) struct Between<'a> {
    bodies: Condensed<'a>,
    newton: Newton,
    stopped: &'a dyn Fn() -> bool,
    /// Of the phase.
    stage: Option<Stage>,
    /// Of the steps: the forces on the unknowns that were not in balance
    /// before them, and what these would do.
    before: Vec<f64>,
    start: Option<Start>,
    moved: Vec<f64>,
    /// The forces along the lines that are not in balance now.
    left: Vec<f64>,
}

impl<'a> Between<'a> {
    pub fn new(bodies: Condensed<'a>, stopped: &'a dyn Fn() -> bool) -> Self {
        Between {
            bodies,
            newton: Newton::default(),
            stopped,
            stage: None,
            before: Vec::new(),
            start: None,
            moved: Vec::new(),
            left: Vec::new(),
        }
    }

    fn stage(&self) -> &Stage {
        self.stage.as_ref().expect("a phase that began")
    }

    fn start(&self) -> &Start {
        self.start.as_ref().expect("steps that began")
    }
}

impl Bodies for Between<'_> {
    fn nodes(&self) -> &[Lines] {
        self.bodies.nodes
    }

    fn first(&self) -> &[usize] {
        &self.bodies.first
    }

    fn size(&self) -> usize {
        self.bodies.size()
    }

    fn begin(&mut self, loose: bool) -> Result<(), SolveError> {
        // Frees the old matrices first.
        self.newton.forget();
        self.stage = None;
        self.stage = Some(self.bodies.stage(loose)?);
        Ok(())
    }

    fn product(&self, q: &[f64]) -> Vec<f64> {
        self.bodies.product(self.stage(), q)
    }

    fn magnitude(&self, q: &[f64]) -> f64 {
        self.bodies.magnitude(q)
    }

    fn place(&mut self, left: Vec<f64>) -> Result<(), SolveError> {
        self.start = Some(self.bodies.start(self.stage(), &left)?);
        self.before = left;
        self.moved = vec![0.0; self.bodies.count()];
        Ok(())
    }

    fn moved(&self) -> &[f64] {
        &self.moved
    }

    fn left(&mut self, change: &[f64]) -> f64 {
        let mut inner = vec![0.0; self.moved.len()];
        dense_product(&self.stage().stiffness, &self.moved, &mut inner);
        self.left = (self.start().force.iter().zip(&inner).zip(change))
            .map(|((f, k), c)| f - k + c)
            .collect();
        let mut all = vec![0.0; self.size()];
        spread(self.nodes(), self.first(), &self.left, &mut all);
        size(&all)
    }

    /// What cancels in the sums of a body that moves far; the look at the
    /// whole bodies judges the rest.
    fn rounding(&self) -> f64 {
        let largest = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let (count, between) = (self.left.len(), &self.stage().stiffness);
        let row = (0..count).map(|i| between[i * count + i]);
        let cancelled = row.fold(0.0, f64::max) * largest(&self.moved);
        let cancelled = cancelled.max(largest(&self.start().force));
        f64::EPSILON * 4.0 * (count as f64).sqrt() * cancelled
    }

    fn step(&mut self, nodes: Vec<[f64; 4]>) -> Result<Step, SolveError> {
        let between = &self.stage.as_ref().expect("a phase that began").stiffness;
        let motion = (self.newton).solve(&self.bodies, between, nodes, &self.left, self.stopped)?;
        let mut against = vec![0.0; motion.len()];
        dense_product(between, &motion, &mut against);
        Ok(Step {
            work: dot(&self.left, &motion),
            energy: dot(&against, &motion),
            motion,
            whole: Vec::new(),
        })
    }

    fn take(&mut self, step: &Step, part: f64) {
        add(&mut self.moved, part, &step.motion);
    }

    fn follow(&self, change: &[f64]) -> Result<Vec<f64>, SolveError> {
        (self.bodies).whole(
            self.stage(),
            self.start(),
            &self.before,
            &self.moved,
            change,
        )
    }
}
