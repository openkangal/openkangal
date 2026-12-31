// SPDX-License-Identifier: AGPL-3.0-or-later
//! Even Out Stress (docs/design/even-out-stress.md): faces grow where the
//! stress along them is high and shrink where it is low. What it asks for and
//! gives is `kangal_model::analysis::EVEN`.

mod asked;
pub(super) mod meeting;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::on_voxels::{self, of_elastic, of_space, refuse, stage, OneBody};
use crate::analysis::{Study, EVEN};
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use crate::engines::{Job, OnMesh, Outcome};
use asked::Asked;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_generate::{grow, Growth, GrowthRound, MovingFaces, MovingSurface, Space};
use kangal_kernel::draft::tangent_closure;
use kangal_topology::elastic::stiffness::isotropic;
use outcome::Found;

struct EvenEngine;

/// The study on its one body.
struct Case<'a> {
    asked: Asked,
    one: OneBody<'a>,
    /// The faces chosen to move.
    chosen: Vec<usize>,
}

impl<'a> Case<'a> {
    fn new(job: &Job, one: OneBody<'a>) -> Result<Case<'a>, AnalysisError> {
        let mut chosen = one.marked(job, EVEN.loads[0].id, |faces, _| faces).concat();
        chosen.sort_unstable();
        chosen.dedup();
        if chosen.is_empty() {
            return Err(refuse("no face may move: add Moving Faces"));
        }
        let asked = Asked::of(job.study)?;
        Ok(Case { asked, one, chosen })
    }

    /// The faces that hold or are loaded: they stay.
    fn bound(&self, loaded: Vec<Vec<usize>>) -> Result<Vec<usize>, AnalysisError> {
        let mut out = loaded.concat();
        out.extend(self.one.holds()?.into_iter().flat_map(|h| h.faces));
        if out.iter().any(|f| self.chosen.contains(f)) {
            return Err(refuse(
                "a face that may move is held or loaded: such faces stay where they are",
            ));
        }
        Ok(out)
    }

    fn compute(&self, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let stopped = watch.stopped;
        let asked = &self.asked;
        let body = self.one.body();
        let bound = self.bound(self.one.loaded(meshed)?)?;
        let mut beside = tangent_closure(body.solid, &self.chosen, &bound);
        beside.retain(|f| !self.chosen.contains(f));
        let solid = self.one.solid()?;
        let bounds = solid.solid_distance().bounds();
        let cell = on_voxels::cell(asked.voxel, bounds, 0.5 * asked.farthest())?;
        if cell > asked.farthest() {
            return Err(refuse(format!(
                "the voxels ({cell:.2} mm) are larger than the way the faces may go: use smaller \
                 voxels, or let the faces go farther"
            )));
        }
        stage(watch, Stage::Solve)?;
        let mut space =
            Space::with_room(solid.clone(), cell, asked.spare(cell), &stopped).map_err(of_space)?;
        for h in self.one.holds()? {
            space.hold(&h.faces, h.axes).map_err(of_space)?;
        }
        let forces = self.one.forces(&space, meshed, asked.together)?;
        let moving = [&self.chosen[..], &beside[..]].concat();
        let faces = MovingFaces {
            chosen: &self.chosen,
            beside: &beside,
            bound: &meeting::bound(body.solid, &solid, &moving, 0.01 * cell),
            fade: asked.fade(cell),
        };
        let surface = MovingSurface::of(&space, faces, &stopped).map_err(of_space)?;
        let (names, loads): (Vec<_>, Vec<_>) = forces.into_iter().unzip();
        let growth = Growth {
            model: space.model,
            material: isotropic(body.material.young, body.material.poisson),
            loads,
            aim: asked.aim,
            moving: surface.moving.clone(),
            within: Some(surface.within.clone()),
            reach: asked.reach,
            radius: asked.radius(cell),
            rounds: asked.rounds,
        };
        let mut report = |_: &GrowthRound| {
            // Whether to go on is asked by `stopped`.
            (watch.stage)(Stage::Solve);
        };
        let grown = grow(&growth, &surface.distance, &mut report, &stopped);
        let grown = grown.map_err(of_elastic)?;
        stage(watch, Stage::Stress)?;
        let found = Found {
            asked,
            growth: &growth,
            surface: &surface,
            grown: &grown,
            names: &names,
            density: body.density.unwrap_or(0.0),
        };
        found.computed(solid, &stopped)
    }
}

impl OnMesh for EvenEngine {
    /// The rounds with the body before them, and the look at the finished one.
    fn stages(&self, study: &Study) -> usize {
        3 + Asked::of(study).map_or(1, |a| a.rounds)
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        let case = OneBody::alone(job, solid).and_then(|one| Case::new(job, one));
        case.and_then(|c| c.bound(Vec::new())).err()
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        Case::new(job, OneBody::alone(job, solid)?)?.compute(meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let (one, meshed) = OneBody::among(job, meshes, watch)?;
        Case::new(job, one)?.compute(&meshed, watch)
    }
}
