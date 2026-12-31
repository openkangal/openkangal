// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds whose volume is a limit and not a must: of parts that load
//! themselves, whose slopes go both ways; under a greatest thickness; cut from the
//! full block; and for natural frequencies. All go by moving asymptotes.

use super::{Step, Work, GOAL};
use crate::limits::{stiffness, Read};
use crate::problem::{Cell, Goal, Problem, Process, TopologyError};
use crate::shape::Walked;
use crate::stage::Stage;
use crate::update::{Measure, Moving, Slopes};

/// The three forms of the part in a round, and the means they come from.
pub(super) struct Forms<'f> {
    pub averages: &'f [f32],
    pub eroded: &'f Walked,
    pub middle: &'f Walked,
    pub dilated: &'f Walked,
}

/// Is the volume of the goal the most, and not what is to be reached?
pub(crate) fn is_at_most(problem: &Problem) -> bool {
    match problem.goal {
        Goal::Stiffest { .. } => {
            let cut = matches!(problem.shape.process, Process::Cut(_));
            cut || problem.weighs() || problem.shape.widest.is_some()
        }
        Goal::Highest { .. } => true,
        Goal::Lightest { .. } => false,
    }
}

fn added(mut a: Vec<f32>, b: &[f32]) -> Vec<f32> {
    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
    a
}

impl Work<'_> {
    /// Derivatives by the numbers, of what comes from the eroded part and, when
    /// the material loads itself, from the part between.
    pub(super) fn slopes(&self, forms: &Forms, read: Read) -> Slopes {
        let by = self.way.back(forms.averages, forms.eroded, read.by_density);
        let by = match read.by_weight {
            Some(own) => added(by, &self.way.back(forms.averages, forms.middle, own)),
            None => by,
        };
        Slopes {
            value: read.value,
            by,
        }
    }

    /// The greatest thickness as a limit, once the edges are clear enough to
    /// have one. It looks at the dilated part: what is a slit there
    /// is one in the others.
    pub(super) fn thickness(&self, forms: &Forms, stage: &Stage) -> Option<Slopes> {
        let widest = self.widest.as_ref().filter(|_| stage.is_clear())?;
        let own = widest.read(&forms.dilated.density);
        Some(Slopes {
            value: own.value,
            by: self.way.back(forms.averages, forms.dilated, own.by_density),
        })
    }

    /// The volume as a limit: that of the part between, with the slopes of the
    /// dilated one scaled to it.
    fn filling(&self, forms: &Forms, cost: &[f32], volume: f64) -> Slopes {
        let own = self.volume(&forms.middle.density);
        let wide = self.volume(&forms.dilated.density).max(1e-9);
        let part = (own / (wide * volume)) as f32;
        Slopes {
            value: own / volume - 1.0,
            by: cost.iter().map(|c| c * part).collect(),
        }
    }

    /// Whether a cut part still comes down from the full block: until then its
    /// goal gets worse with every round, and that is no fault.
    fn comes_down(&self, forms: &Forms, volume: f64) -> bool {
        matches!(self.problem.shape.process, Process::Cut(_))
            && self.volume(&forms.middle.density) > 1.05 * volume
    }

    /// The next numbers, or those to go back to. `goal`: the derivatives of the
    /// logarithm of what is made small, which is `measure`.
    fn bounded(
        &mut self,
        x: &[f32],
        forms: &Forms,
        (measure, goal): (f64, Vec<f32>),
        cost: &[f32],
        stage: &Stage,
    ) -> (Vec<f32>, f64) {
        let volume = self.problem.goal.volume().unwrap_or(1.0);
        let mut limits = vec![self.filling(forms, cost, volume)];
        limits.extend(self.thickness(forms, stage));
        let over = limits.iter().map(|l| l.value);
        let over = over.fold(f64::NEG_INFINITY, kangal_field::larger);
        // Under a rising penalty the same part is worse in every round.
        if self.comes_down(forms, volume) || stage.rising() {
            self.trust.forget();
        }
        let new = match self.trust.judge(x, Measure::Compliance(measure)) {
            Some(back) => back,
            None => {
                let way = stage.way() * self.trust.part();
                self.moved(x, &goal, &limits, way)
            }
        };
        (new, over)
    }

    /// The stiffest part with at most a volume.
    pub(super) fn stiffer(
        &mut self,
        x: &[f32],
        forms: &Forms,
        problem: &Problem,
        cost: &[f32],
        stage: &Stage,
    ) -> (Vec<f32>, f64) {
        let Goal::Stiffest { over, .. } = self.problem.goal else {
            return (x.to_vec(), 0.0);
        };
        let whole = self.joined(&self.answers, over);
        let (gain, weight) = self.gain(problem, &forms.eroded.density, &self.answers, over);
        let part = -1.0 / whole.max(f64::MIN_POSITIVE);
        let scaled = |v: Vec<f32>| -> Vec<f32> {
            v.into_iter()
                .map(|v| (part * f64::from(v)) as f32)
                .collect()
        };
        let read = Read {
            value: 0.0,
            by_density: scaled(gain),
            by_weight: weight.map(scaled),
        };
        let goal = self.slopes(forms, read).by;
        self.bounded(x, forms, (whole, goal), cost, stage)
    }

    /// The round of a part with natural frequencies as high as can be.
    pub(super) fn higher(
        &mut self,
        x: &[f32],
        forms: &Forms,
        problem: &Problem,
        cost: &[f32],
        stage: &Stage,
    ) -> Result<Step, TopologyError> {
        // Its stiffness and its mass are those of one form: the mass of the part
        // between on the stiffness of the eroded one would leave a skin that
        // swings by itself.
        let density = &forms.eroded.density;
        let own = {
            let share = [stiffness(problem, density)];
            let solver = &self.solver;
            let mut ready = solver.prepare(&share, self.stopped)?;
            let tones = &mut self.tones;
            tones.swing(problem, solver, &mut ready, density, self.stopped)?
        };
        let read = Read {
            value: 0.0,
            by_density: own.by_density.iter().map(|v| -v).collect(),
            by_weight: None,
        };
        let goal = self.slopes(forms, read).by;
        let (new, over) = self.bounded(x, forms, (own.slowness, goal), cost, stage);
        Ok(Step {
            new,
            middle: forms.middle.density.clone(),
            compliance: Vec::new(),
            tones: own.tones,
            over,
            missed: over,
        })
    }

    /// The numbers for the least goal within the limits, by moving asymptotes.
    pub(super) fn moved(
        &mut self,
        x: &[f32],
        goal: &[f32],
        limits: &[Slopes],
        way: f32,
    ) -> Vec<f32> {
        // Only free numbers take part.
        let free: Vec<usize> = (0..x.len())
            .filter(|&e| self.problem.cells[e] == Cell::Free)
            .collect();
        let pick = |v: &[f32], by: f32| -> Vec<f32> { free.iter().map(|&e| v[e] * by).collect() };
        let own = pick(x, 1.0);
        let goal = Slopes {
            value: 0.0,
            by: pick(goal, GOAL),
        };
        let limits: Vec<Slopes> = limits
            .iter()
            .map(|l| Slopes {
                value: l.value,
                by: pick(&l.by, 1.0),
            })
            .collect();
        let moving = self.moving.get_or_insert_with(|| Moving::new(&own));
        let new = moving.next(&own, &goal, &limits, way);
        let mut out = x.to_vec();
        for (e, v) in free.into_iter().zip(new) {
            out[e] = v;
        }
        out
    }
}
