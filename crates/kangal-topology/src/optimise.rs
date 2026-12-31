// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds of an optimisation.

mod bounded;

use crate::best::{Best, MET};
use crate::drive::work_of_own;
use crate::elastic::{Displacements, Force, Prepared, Solver, Tolerance};
use crate::limits::{self, slopes_of_energy, stiffness, Answers, Watch};
use crate::problem::{Cell, Goal, Limit, Over, Problem, Process, TopologyError};
use crate::shape::{Walked, Way, Widest, DILATED, ERODED, MIDDLE};
use crate::stage::Stage;
use crate::tone::Tones;
use crate::update::{fill, Measure, Moving, Trust};
use bounded::Forms;
use kangal_voxel::Dense;

pub(crate) use bounded::is_at_most;

/// A round that is done, for the live picture.
#[derive(Clone, Copy, Debug)]
pub struct Round<'a> {
    /// Counted from 1.
    pub number: usize,
    /// The most rounds there will be.
    pub of: usize,
    /// The density of every voxel.
    pub density: &'a [f32],
    /// The filled part of the space.
    pub volume: f64,
    /// The compliance of every load case, N mm.
    pub compliance: &'a [f64],
    /// The lowest natural frequencies, Hz, when they are the goal.
    pub tones: &'a [f64],
    /// The largest change of a density.
    pub change: f64,
    /// How far the worst limit is passed, as a part of it (at most 0: all
    /// are met).
    pub over: f64,
}

/// The optimised part.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// 0 to 1 for every voxel.
    pub density: Dense<f32>,
    pub volume: f64,
    /// The compliance of every load case, N mm.
    pub compliance: Vec<f64>,
    /// The same for the full space: what the material that was taken away
    /// cost.
    pub full_compliance: Vec<f64>,
    /// The value of every limit.
    pub limits: Vec<f64>,
    /// How undecided the voxels are: 0 all full or empty, 1 all half.
    pub undecided: f64,
    pub rounds: usize,
    /// Whether it settled before the rounds ran out.
    pub settled: bool,
    /// The displacements of every load case; when natural frequencies are the
    /// goal the shape of each, its largest way 1 mm.
    pub answers: Vec<Displacements>,
    /// These frequencies, Hz, and those of the full space.
    pub tones: Vec<f64>,
    pub full_tones: Vec<f64>,
    /// The part of the free material that is thicker than the greatest
    /// thickness; 0 without one.
    pub too_thick: f64,
    /// The difference of loads and reactions over the loads, worst case.
    pub unbalanced: f64,
}

/// Load cases are joined for the worst by a mean with this power.
const WORST: f64 = 8.0;
/// The derivatives of a goal, as a part of it, are taken so many times:
/// beside this the price of a passed limit is high.
const GOAL: f32 = 10.0;
/// A cut part starts nearly full: with the volume asked for the shade of many
/// half full voxels would fill it anyway.
const NEARLY_FULL: f32 = 0.9;
/// So much denser, as a part, the middle of the space begins than its corners.
const INSIDE: f32 = 0.05;

/// Optimises `problem`, telling `report` about each round. `start`:
/// densities to begin from, one for each voxel.
pub fn optimise(
    problem: &Problem,
    start: Option<&[f32]>,
    report: &mut dyn FnMut(&Round),
    stopped: &dyn Fn() -> bool,
) -> Result<Outcome, TopologyError> {
    problem.check()?;
    let guarded = guarded(problem);
    let problem = guarded.as_ref().unwrap_or(problem);
    if start.is_some_and(|s| s.len() != problem.cells.len()) {
        return Err(TopologyError::Cells);
    }
    let mut own = Work::new(problem, stopped)?;
    let mut x = own.first(start);
    let mut stage = Stage::new(problem);
    let mut settled = false;
    let mut rounds = 0;
    let mut last = vec![0f32; x.len()];
    while rounds < problem.run.rounds && !settled {
        rounds += 1;
        let step = own.round(&x, &stage)?;
        let change = x
            .iter()
            .zip(&step.new)
            .map(|(a, b)| f64::from((a - b).abs()))
            // What is not a number is no rest.
            .fold(0.0, |m, c| if c > m || c.is_nan() { c } else { m });
        report(&Round {
            number: rounds,
            of: problem.run.rounds,
            density: &step.middle,
            volume: own.volume(&step.middle),
            compliance: &step.compliance,
            tones: &step.tones,
            change,
            over: step.over,
        });
        let (moved, all) = last.iter().zip(&step.middle).fold((0.0, 0.0), |s, (a, b)| {
            (s.0 + f64::from((a - b).abs()), s.1 + f64::from(*b))
        });
        x = step.new;
        last = step.middle;
        settled = stage.next(change, moved / all, step.missed);
    }
    own.finish(&x, &stage, rounds, settled)
}

/// Under a stress limit a part that is cut from its load or its supports would
/// be the lightest without stress: no more than this times the compliance of
/// the full space.
const LOOSE: f64 = 10.0;

/// The problem with the voxels at its loads kept, when a stress is limited:
/// the stress there does not count, so nothing else would hold them.
fn guarded(problem: &Problem) -> Option<Problem> {
    let Goal::Lightest { limits } = &problem.goal else {
        return None;
    };
    if !limits.iter().any(|l| matches!(l, Limit::Stress { .. })) {
        return None;
    }
    let mut loaded = vec![false; problem.model.node_count()];
    for (n, _) in problem.loads.iter().flat_map(|l| &l.force.on) {
        loaded[*n] = true;
    }
    let mut own = problem.clone();
    for (e, c) in own.cells.iter_mut().enumerate() {
        let at_load = || problem.model.corner_nodes(e).iter().any(|n| loaded[*n]);
        if *c == Cell::Free && at_load() {
            *c = Cell::Kept;
        }
    }
    Some(own)
}

struct Step {
    new: Vec<f32>,
    /// The part itself, between eroded and dilated.
    middle: Vec<f32>,
    compliance: Vec<f64>,
    tones: Vec<f64>,
    over: f64,
    /// How far what is asked for is missed: the limits or the volume.
    missed: f64,
}

struct Work<'a> {
    problem: &'a Problem,
    stopped: &'a dyn Fn() -> bool,
    solver: Solver,
    way: Way,
    widest: Option<Widest>,
    /// When natural frequencies are the goal.
    tones: Tones,
    full_tones: Vec<f64>,
    /// Voxels that are not empty.
    space: f64,
    full: Answers,
    answers: Answers,
    moving: Option<Moving>,
    trust: Trust,
    /// Under limits: the best part measured with these edges.
    best: Best,
    /// The steepness of the edges the trust was won with.
    edges: usize,
    /// Those of the goal, then those that keep the part from cutting
    /// itself loose.
    limits: Vec<Limit>,
    /// How far the part itself passed a limit when it was last measured.
    missed: f64,
    watch: Watch,
    /// What the eroded part reaches of each limited value when the part
    /// itself reaches 1.
    ease: Vec<f64>,
}

impl<'a> Work<'a> {
    fn new(problem: &'a Problem, stopped: &'a dyn Fn() -> bool) -> Result<Work<'a>, TopologyError> {
        let asked: &[Limit] = match &problem.goal {
            Goal::Stiffest { .. } | Goal::Highest { .. } => &[],
            Goal::Lightest { limits } => limits,
        };
        let solver = Solver::new(&problem.model, &[problem.material])?;
        let mut own = Work {
            problem,
            stopped,
            solver,
            way: Way::new(&problem.model.frame, &problem.cells, &problem.shape),
            widest: Widest::new(&problem.model.frame, &problem.cells, &problem.shape),
            tones: Tones::default(),
            full_tones: Vec::new(),
            space: problem.cells.iter().filter(|c| **c != Cell::Empty).count() as f64,
            full: Vec::new(),
            answers: Vec::new(),
            moving: None,
            // With limits it is wise to begin with care.
            trust: Trust::new(if asked.is_empty() { 1.0 } else { 0.5 }),
            best: Best::default(),
            edges: 0,
            limits: asked.to_vec(),
            missed: f64::NEG_INFINITY,
            watch: Watch::new(problem, asked),
            ease: vec![1.0; asked.len()],
        };
        let full: Vec<f32> = problem
            .cells
            .iter()
            .map(|c| f32::from(u8::from(*c != Cell::Empty)))
            .collect();
        if matches!(problem.goal, Goal::Highest { .. }) {
            own.full_tones = {
                let share = [stiffness(problem, &full)];
                let mut ready = own.solver.prepare(&share, stopped)?;
                let found = own.tones.last(problem, &mut ready, &full, stopped)?;
                found.0
            };
            return Ok(own);
        }
        own.full = own.solve([&full, &full], problem.run.residual, false)?;
        for (n, limit) in asked.iter().enumerate() {
            // The full part is the stiffest, but a corner that is taken away
            // can bear more than a full one, and one that loads itself may
            // go down less with less of it.
            let weighs = !problem.loads[limit.load()].own.is_empty();
            if weighs || matches!(limit, Limit::Stress { .. }) {
                continue;
            }
            let best = own
                .watch
                .value(problem, &own.solver, limit, &full, &own.full);
            if best > limit.at_most() {
                return Err(TopologyError::OutOfReach { limit: n, best });
            }
        }
        for load in (0..problem.loads.len()).filter(|n| {
            let stress = |l: &Limit| matches!(l, Limit::Stress { .. }) && l.load() == *n;
            asked.iter().any(stress)
        }) {
            own.limits.push(Limit::Compliance {
                load,
                at_most: LOOSE * own.full[load].compliance,
            });
        }
        own.ease.resize(own.limits.len(), 1.0);
        own.watch.widen(own.limits.len());
        own.answers.clone_from(&own.full);
        Ok(own)
    }

    fn tolerance(&self, residual: f64) -> Tolerance {
        Tolerance {
            residual,
            ..Tolerance::default()
        }
    }

    /// With the stiffness of one density and the weight of another.
    fn solve(
        &self,
        [density, weight]: [&[f32]; 2],
        residual: f64,
        near: bool,
    ) -> Result<Answers, TopologyError> {
        let share = [stiffness(self.problem, density)];
        let mut ready = self.solver.prepare(&share, self.stopped)?;
        Ok(self.answers_of(&mut ready, &self.forces(weight), residual, near)?)
    }

    /// What acts on a part in each load case.
    fn forces(&self, density: &[f32]) -> Vec<Force> {
        let loads = self.problem.loads.iter();
        loads.map(|l| self.problem.force_on(l, density)).collect()
    }

    fn answers_of(
        &self,
        ready: &mut Prepared,
        forces: &[Force],
        residual: f64,
        near: bool,
    ) -> Result<Answers, crate::elastic::ElasticError> {
        let forces = forces.iter().enumerate();
        forces
            .map(|(n, force)| {
                let start = near.then(|| self.answers.get(n)).flatten();
                ready.solve(force, start, self.tolerance(residual), self.stopped)
            })
            .collect()
    }

    /// The filled part of the space.
    fn volume(&self, density: &[f32]) -> f64 {
        density.iter().map(|d| f64::from(*d)).sum::<f64>() / self.space
    }

    /// The numbers of the first round: the volume spread evenly, or the
    /// densities given.
    fn first(&self, start: Option<&[f32]>) -> Vec<f32> {
        let even = match &self.problem.goal {
            Goal::Stiffest { .. } | Goal::Highest { .. }
                if matches!(self.problem.shape.process, Process::Cut(_)) =>
            {
                NEARLY_FULL
            }
            Goal::Stiffest { volume, .. } | Goal::Highest { volume, .. } => {
                let kept = self.problem.cells.iter().filter(|c| **c == Cell::Kept);
                let kept = kept.count() as f64;
                ((volume * self.space - kept) / (self.space - kept)) as f32
            }
            // From the safe side.
            Goal::Lightest { .. } => 0.85,
        };
        let denser = self.denser_inside();
        let cells = self.problem.cells.iter().enumerate();
        cells
            .map(|(e, c)| match c {
                Cell::Free => match (start, &denser) {
                    (Some(s), _) => s[e].clamp(0.0, 1.0),
                    (None, Some(d)) => (even * d[e]).clamp(0.0, 1.0),
                    (None, None) => even,
                },
                Cell::Kept => 1.0,
                Cell::Empty => 0.0,
            })
            .collect()
    }

    /// How many times as dense as the mean each voxel begins: a little more
    /// inside. In a bar that is pulled or conducts evenly no place is better than
    /// another, so an even grey stays even; the edges then sharpen all of it at
    /// once and cut the bar through. `None`: the start counts as it is given,
    /// for the grey never gets edges, the part begins nearly full, or no volume
    /// is asked for.
    fn denser_inside(&self) -> Option<Vec<f32>> {
        let is_grey = matches!(
            self.problem.goal,
            Goal::Stiffest { .. } | Goal::Highest { .. }
        );
        let is_cut = matches!(self.problem.shape.process, Process::Cut(_));
        if !is_grey || is_cut || !self.problem.shape.crisp {
            return None;
        }
        let (frame, cells) = (&self.problem.model.frame, &self.problem.cells);
        let mut used = [(0, 0); 3];
        for (axis, used) in used.iter_mut().enumerate() {
            // The first and the last layer with a voxel of the space.
            let layers = || {
                let full = (0..cells.len()).filter(|e| cells[*e] != Cell::Empty);
                full.map(|e| frame.cube(e)[axis])
            };
            *used = (layers().min()?, layers().max()?);
        }
        let mut out: Vec<f32> = (0..cells.len())
            .map(|e| {
                let at = frame.cube(e);
                let inside = |k: usize| {
                    let (first, last) = used[k];
                    let part = (at[k] as f64 + 0.5 - first as f64) / (last + 1 - first) as f64;
                    (std::f64::consts::PI * part.clamp(0.0, 1.0)).sin()
                };
                (inside(0) * inside(1) * inside(2)) as f32
            })
            .collect();
        let free = || cells.iter().enumerate().filter(|(_, c)| **c == Cell::Free);
        let count = free().count().max(1) as f64;
        let mean = (free().map(|(e, _)| f64::from(out[e])).sum::<f64>() / count) as f32;
        out.iter_mut().for_each(|v| *v = 1.0 + INSIDE * (*v - mean));
        Some(out)
    }

    fn round(&mut self, x: &[f32], stage: &Stage) -> Result<Step, TopologyError> {
        let averages = self.way.averages(x);
        let walk = |level: f64| self.way.densities(&averages, stage.edge(level));
        let (thin, thick) = if stage.delicate() {
            (MIDDLE, MIDDLE)
        } else {
            (ERODED, DILATED)
        };
        let (eroded, middle, dilated) = (walk(thin), walk(MIDDLE), walk(thick));
        let problem = stage.penalised(self.problem);
        if !self.limits.is_empty() && stage.compares() {
            self.compare(&eroded, &middle)?;
        }
        let cost = vec![(1.0 / self.space) as f32; x.len()];
        let cost = self.way.back(&averages, &dilated, cost);
        if self.edges != stage.number {
            self.edges = stage.number;
            self.trust.forget();
            self.best = Best::default();
        }
        let forms = Forms {
            averages: &averages,
            eroded: &eroded,
            middle: &middle,
            dilated: &dilated,
        };
        if matches!(self.problem.goal, Goal::Highest { .. }) {
            return self.higher(x, &forms, &problem, &cost, stage);
        }
        let share = [stiffness(&problem, &eroded.density)];
        let solver = &self.solver;
        let mut ready = solver.prepare(&share, self.stopped)?;
        let forces = self.forces(&middle.density);
        let answers = self.answers_of(&mut ready, &forces, problem.run.residual, true)?;
        let compliance: Vec<f64> = answers.iter().map(|u| u.compliance).collect();
        let mut over: f64 = 0.0;
        let mut new = match &self.problem.goal {
            Goal::Highest { .. } => x.to_vec(),
            Goal::Stiffest { .. } if is_at_most(self.problem) => {
                self.answers.clone_from(&answers);
                let (new, passed) = self.stiffer(x, &forms, &problem, &cost, stage);
                over = passed;
                new
            }
            Goal::Stiffest { volume, over } => {
                let whole = self.joined(&answers, *over);
                let back = self.trust.judge(x, Measure::Compliance(whole));
                let (gain, _) = self.gain(&problem, &eroded.density, &answers, *over);
                let gain = self.way.back(&averages, &eroded, gain);
                // The part itself must have the volume, measured through all
                // steps: steep edges make it anything but linear.
                let own = |x: &[f32]| {
                    let averages = self.way.averages(x);
                    self.volume(&self.way.densities(&averages, stage.edge(MIDDLE)).density)
                };
                match back {
                    Some(back) => back,
                    None => {
                        let way = stage.way() * self.trust.part();
                        fill(x, &gain, &cost, own, *volume, way)
                    }
                }
            }
            Goal::Lightest { .. } => {
                if stage.delicate() {
                    self.missed = self.passed(&middle.density, &answers);
                }
                let thick = self.thickness(&forms, stage);
                if stage.delicate() || stage.compares() {
                    let missed = thick.as_ref().map_or(f64::NEG_INFINITY, |t| t.value);
                    let missed = kangal_field::larger(self.missed, missed);
                    self.best.offer(x, missed, self.volume(&middle.density));
                }
                let mut slopes = Vec::with_capacity(self.limits.len());
                over = f64::NEG_INFINITY;
                let mut own = limits::Round {
                    problem: &problem,
                    solver,
                    ready: &mut ready,
                    density: &eroded.density,
                    answers: &answers,
                    tolerance: Tolerance {
                        residual: problem.run.residual,
                        ..Tolerance::default()
                    },
                    stopped: self.stopped,
                };
                for (n, limit) in self.limits.clone().iter().enumerate() {
                    let read = self.watch.read(&mut own, (n, limit), self.ease[n])?;
                    slopes.push(self.slopes(&forms, read));
                }
                slopes.extend(thick);
                for s in &slopes {
                    over = kangal_field::larger(over, s.value);
                }
                match self.trust.judge(x, Measure::Over(over)) {
                    Some(back) => back,
                    None => self.moved(x, &cost, &slopes, stage.way() * self.trust.part()),
                }
            }
        };
        let missed = match &self.problem.goal {
            Goal::Highest { .. } => over,
            Goal::Stiffest { .. } if is_at_most(self.problem) => over,
            Goal::Stiffest { volume, .. } => (self.volume(&middle.density) / volume - 1.0).abs(),
            Goal::Lightest { .. } => kangal_field::larger(over, self.missed),
        };
        for ((n, x), c) in new.iter_mut().zip(x).zip(&self.problem.cells) {
            if *c != Cell::Free {
                *n = *x;
            }
        }
        self.answers = answers;
        Ok(Step {
            new,
            middle: middle.density,
            compliance,
            tones: Vec::new(),
            over,
            missed,
        })
    }

    /// How much the compliance falls with each density, and with the weight
    /// of each when the material loads itself.
    fn gain(
        &self,
        problem: &Problem,
        density: &[f32],
        answers: &Answers,
        over: Over,
    ) -> (Vec<f32>, Option<Vec<f32>>) {
        let mut out = vec![0f32; density.len()];
        let mut weight = problem.weighs().then(|| vec![0f32; density.len()]);
        for ((u, load), factor) in answers
            .iter()
            .zip(&problem.loads)
            .zip(self.factors(answers, over))
        {
            let energy = self.solver.energies(u, 0);
            let own = slopes_of_energy(problem, density, &energy, -load.weight * factor);
            for (o, v) in out.iter_mut().zip(own) {
                *o += v;
            }
            if let Some(weight) = weight.as_mut().filter(|_| !load.own.is_empty()) {
                let factor = -2.0 * load.weight * factor;
                let own = work_of_own(problem, &self.solver, load, u, factor);
                weight.iter_mut().zip(own).for_each(|(o, v)| *o += v);
            }
        }
        (out, weight)
    }

    /// The compliance that is made least.
    fn joined(&self, answers: &Answers, over: Over) -> f64 {
        let own = answers.iter().zip(&self.problem.loads);
        let own = own.map(|(u, l)| l.weight * u.compliance);
        match over {
            Over::All => own.sum(),
            Over::Worst => own.fold(0.0, kangal_field::larger),
        }
    }

    /// How much each load case counts in the whole.
    fn factors(&self, answers: &Answers, over: Over) -> Vec<f64> {
        let loads = &self.problem.loads;
        let own: Vec<f64> = answers
            .iter()
            .zip(loads)
            .map(|(u, l)| l.weight * u.compliance)
            .collect();
        let largest = own.iter().copied().fold(0.0, f64::max);
        match over {
            Over::All => vec![1.0; own.len()],
            Over::Worst => own
                .iter()
                .map(|c| (c / largest).powf(WORST - 1.0))
                .collect(),
        }
    }

    /// Finds what the eroded part may reach so that the part itself reaches
    /// the limit.
    fn compare(&mut self, eroded: &Walked, middle: &Walked) -> Result<(), TopologyError> {
        let residual = self.problem.run.residual;
        let read = |density: &[f32]| -> Result<Vec<f64>, TopologyError> {
            let answers = self.solve([density, &middle.density], residual, true)?;
            Ok(self.reached(density, &answers))
        };
        let (eroded, middle) = (read(&eroded.density)?, read(&middle.density)?);
        self.missed = self.over(&middle);
        for (ease, (e, m)) in self.ease.iter_mut().zip(eroded.iter().zip(&middle)) {
            if *m > 0.0 && *e > 0.0 {
                *ease = (e / m).clamp(0.5, 20.0);
            }
        }
        Ok(())
    }

    /// The value of every limit for a part.
    fn reached(&self, density: &[f32], answers: &Answers) -> Vec<f64> {
        let value = |l| {
            self.watch
                .value(self.problem, &self.solver, l, density, answers)
        };
        self.limits.iter().map(value).collect()
    }

    /// How far the worst of these values passes its limit, as a part of it.
    fn over(&self, reached: &[f64]) -> f64 {
        let each = reached.iter().zip(&self.limits);
        each.map(|(v, l)| v / l.at_most() - 1.0)
            .fold(f64::NEG_INFINITY, kangal_field::larger)
    }

    fn passed(&self, density: &[f32], answers: &Answers) -> f64 {
        self.over(&self.reached(density, answers))
    }

    /// The part of the numbers `x`, or a better one that was measured before:
    /// no round has judged the last step.
    fn finish(
        &mut self,
        x: &[f32],
        stage: &Stage,
        rounds: usize,
        settled: bool,
    ) -> Result<Outcome, TopologyError> {
        let last = self.outcome(x, stage, rounds, settled)?;
        // Those measured with other edges say nothing about these.
        if !matches!(self.problem.goal, Goal::Lightest { .. }) || self.edges != stage.number {
            return Ok(last);
        }
        let missed = self.passed(last.density.values(), &last.answers);
        let missed = match last.too_thick > MET {
            true => kangal_field::larger(missed, last.too_thick),
            false => missed,
        };
        self.best.offer(x, missed, last.volume);
        match self.best.take() {
            Some(best) if best != x => self.outcome(&best, stage, rounds, settled),
            _ => Ok(last),
        }
    }

    fn outcome(
        &mut self,
        x: &[f32],
        stage: &Stage,
        rounds: usize,
        settled: bool,
    ) -> Result<Outcome, TopologyError> {
        let averages = self.way.averages(x);
        let density = self.way.densities(&averages, stage.edge(MIDDLE)).density;
        let share = [stiffness(self.problem, &density)];
        let mut ready = self.solver.prepare(&share, self.stopped)?;
        let forces = self.forces(&density);
        let mut answers = self.answers_of(&mut ready, &forces, 1e-6, true)?;
        let unbalanced = unbalanced(&forces, &ready, &answers);
        let compliance = answers.iter().map(|u| u.compliance).collect();
        let mut limits = self.reached(&density, &answers);
        let mut tones = Vec::new();
        if matches!(self.problem.goal, Goal::Highest { .. }) {
            let own = &mut self.tones;
            (tones, answers) = own.last(self.problem, &mut ready, &density, self.stopped)?;
        }
        let asked = match &self.problem.goal {
            Goal::Stiffest { .. } | Goal::Highest { .. } => 0,
            Goal::Lightest { limits } => limits.len(),
        };
        limits.truncate(asked);
        let grey: f64 = density.iter().map(|d| f64::from(d * (1.0 - d))).sum();
        Ok(Outcome {
            volume: self.volume(&density),
            compliance,
            tones,
            full_tones: self.full_tones.clone(),
            too_thick: (self.widest.as_ref()).map_or(0.0, |w| w.too_thick(&density)),
            full_compliance: self.full.iter().map(|u| u.compliance).collect(),
            limits,
            undecided: 4.0 * grey / self.space,
            rounds,
            settled,
            density: Dense::new(self.problem.model.frame, density),
            answers,
            unbalanced,
        })
    }
}

/// The difference of loads and reactions over the size of the loads.
fn unbalanced(forces: &[Force], ready: &Prepared, answers: &Answers) -> f64 {
    let own = forces.iter().zip(answers).map(|(force, u)| {
        let size: f64 = force.on.iter().map(|(_, f)| f.length()).sum();
        let off = (force.total() + ready.reaction(u, force)).length();
        // A case may leave the part without a load.
        if off == 0.0 {
            0.0
        } else {
            off / size
        }
    });
    own.fold(0.0, kangal_field::larger)
}
