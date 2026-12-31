// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Shape (docs/design/optimise-shape.md): the body of the study is
//! the space the material may fill. What it asks for and gives is
//! `kangal_model::analysis::SHAPE`.

mod asked;
pub(super) mod finished;
pub(super) mod made;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::on_voxels::{of_elastic, of_space, refuse, stage, OneBody};
use crate::analysis::{Settings, Study, SHAPE};
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use crate::engines::{Job, OnMesh, Outcome};
use asked::{weights, Asked};
use glam::DVec3;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_generate::Space;
use kangal_implicit::BrepDistance;
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::{Displacements, Solver, Tolerance};
use kangal_topology::{optimise, Cell, Load, Problem, Run, TopologyError};
use outcome::Found;
use std::sync::Arc;

struct ShapeEngine;

pub(super) fn of_topology(e: TopologyError) -> AnalysisError {
    match e {
        TopologyError::Elastic(e) => of_elastic(e),
        e => refuse(e.to_string()),
    }
}

/// What a round showed: the material left (%), how many times as soft as
/// the full body the shape is in the load case that suffers most, and its lowest
/// natural frequency, Hz, when that is wanted.
struct RoundSeen {
    left: f64,
    softer: f64,
    tone: Option<f64>,
}

/// Faces that stay material, to this depth, mm.
struct Keep {
    faces: Vec<usize>,
    depth: f64,
}

/// The study on its one body.
struct Case<'a> {
    asked: Asked,
    one: OneBody<'a>,
    keeps: Vec<Keep>,
}

impl<'a> Case<'a> {
    fn new(job: &Job, one: OneBody<'a>) -> Result<Case<'a>, AnalysisError> {
        let keep = |faces, s: &Settings| Keep {
            faces,
            depth: s.get("depth"),
        };
        Ok(Case {
            asked: Asked::of(job.study)?,
            keeps: one.marked(job, SHAPE.loads[0].id, keep),
            one,
        })
    }

    /// Would no material at all be best, or is there nothing to do it for?
    fn is_sound(&self, space: &Space) -> Result<(), AnalysisError> {
        if !self.keeps.is_empty() {
            return Ok(());
        }
        let has_mass = || {
            let carried = self.one.carried(space)?;
            Ok::<bool, AnalysisError>(carried.iter().any(|(_, m)| *m > 0.0))
        };
        if self.asked.swings() && !has_mass()? {
            return Err(refuse(
                "nothing has to swing with the part, so the least material would be best: add a \
                 Carried Mass or Keep Material",
            ));
        }
        Ok(())
    }

    fn space(
        &self,
        solid: Arc<BrepDistance>,
        bounds: (DVec3, DVec3),
        meshed: &Meshed,
    ) -> Result<Space, AnalysisError> {
        let stopped = crate::progress::cancelled;
        let made = &self.asked.made;
        let cell = made.cell(bounds)?;
        let mut space = Space::within(solid, bounds, cell, 0, &stopped).map_err(of_space)?;
        for k in &self.keeps {
            space.keep(&k.faces, k.depth);
        }
        for faces in self.one.stood_on(meshed)? {
            space.keep(&faces, made.depth);
        }
        for h in self.one.holds()? {
            space.keep(&h.faces, made.depth);
            space.hold(&h.faces, h.axes).map_err(of_space)?;
        }
        Ok(space)
    }

    /// The names of the load cases and the loads; none when natural
    /// frequencies are wanted.
    fn cases(
        &self,
        space: &Space,
        meshed: &Meshed,
    ) -> Result<(Vec<String>, Vec<Load>), AnalysisError> {
        if self.asked.swings() {
            return Ok((Vec::new(), Vec::new()));
        }
        let all = self.one.cases(space, meshed, self.asked.together)?;
        let (names, loads): (Vec<String>, Vec<Load>) = all.into_iter().unzip();
        if self.keeps.is_empty() && loads.iter().any(|l| l.force.on.is_empty()) {
            return Err(refuse(
                "a load case has only the mass of the part itself, so the least material would \
                 be best: load a face too, let the loads act at once, or mark what must stay with \
                 Keep Material",
            ));
        }
        Ok((names, loads))
    }

    fn compute(&self, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let stopped = watch.stopped;
        let body = self.one.body();
        let solid = self.one.solid()?;
        stage(watch, Stage::Solve)?;
        let made = &self.asked.made;
        let bounds = made.bounds(body.solid, &solid);
        let space = self.space(solid.clone(), bounds, meshed)?;
        self.is_sound(&space)?;
        let (names, loads) = self.cases(&space, meshed)?;
        let carried = match self.asked.swings() {
            true => self.one.carried(&space)?,
            false => Vec::new(),
        };
        let mut problem = Problem {
            shape: made.shape(&space.model.frame, bounds),
            // Until the full body has said what is measured by it.
            goal: self.asked.goal(&[], self.one.per_volume(), Vec::new()),
            run: made.run(Run::default()),
            loads,
            model: space.model,
            material: isotropic(body.material.young, body.material.poisson),
            cells: space.cells,
        };
        let full = full_answers(&problem, &stopped)?;
        let full: Vec<f64> = full.iter().map(|u| u.compliance).collect();
        problem.goal = self.asked.goal(&full, self.one.per_volume(), carried);
        for (l, weight) in problem.loads.iter_mut().zip(weights(&full)) {
            l.weight = weight;
        }
        let mut rounds: Vec<RoundSeen> = Vec::new();
        let done = optimise(
            &problem,
            None,
            &mut |r| {
                let soft = r.compliance.iter().zip(&full).map(|(c, f)| c / f);
                rounds.push(RoundSeen {
                    left: 100.0 * r.volume,
                    softer: soft.fold(0.0, f64::max),
                    tone: r.tones.first().copied(),
                });
                // Whether to go on is asked by `stopped`.
                (watch.stage)(Stage::Solve);
            },
            &stopped,
        );
        let done = done.map_err(of_topology)?;
        stage(watch, Stage::Stress)?;
        let found = Found {
            asked: &self.asked,
            problem: &problem,
            done: &done,
            full: &full,
            names: &names,
            rounds: &rounds,
            density: body.density.unwrap_or(0.0),
        };
        found.computed(solid, &stopped)
    }
}

/// The full space under each load.
pub(in crate::forms) fn full_answers(
    problem: &Problem,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Displacements>, AnalysisError> {
    if problem.loads.is_empty() {
        return Ok(Vec::new());
    }
    let solver = Solver::new(&problem.model, &[problem.material]).map_err(of_elastic)?;
    let of = |c: &Cell| f32::from(u8::from(*c != Cell::Empty));
    let full: Vec<f32> = problem.cells.iter().map(of).collect();
    let share = [full];
    let mut ready = solver.prepare(&share, stopped).map_err(of_elastic)?;
    let each = problem.loads.iter().map(|l| {
        let force = problem.force_on(l, &share[0]);
        let u = ready.solve(&force, None, Tolerance::default(), stopped);
        u.map_err(of_elastic)
    });
    each.collect()
}

impl OnMesh for ShapeEngine {
    /// The rounds, the solution of the full body before them and the look at
    /// the finished body after them.
    fn stages(&self, study: &Study) -> usize {
        2 + Asked::of(study).map_or(1, |a| a.made.rounds)
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        OneBody::alone(job, solid).and_then(|one| one.holds()).err()
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        Case::new(job, OneBody::alone(job, solid)?)?.compute(meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let (one, meshed) = OneBody::among(job, meshes, watch)?;
        Case::new(job, one)?.compute(&meshed, watch)
    }
}
