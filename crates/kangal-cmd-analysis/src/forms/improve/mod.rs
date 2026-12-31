// SPDX-License-Identifier: AGPL-3.0-or-later
//! Improve Shape (docs/design/improve-shape.md): chosen faces move along the
//! changes of a result with the shape, step by step, each computed anew. What
//! it asks for and gives is `kangal_model::analysis::IMPROVE`.

mod asked;
mod grid;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::even::meeting;
use super::on_voxels::{self, of_space, refuse, stage, OneBody};
use crate::analysis::{Study, IMPROVE};
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use crate::engines::{Job, OnMesh, Outcome};
use asked::Asked;
use glam::DVec3;
use kangal_analysis::adjoint::{reshape, Reshape};
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_generate::{MovingFaces, MovingSurface, Space};
use kangal_implicit::{DistanceLeaf, GridLeaf};
use kangal_voxel::Dense;
use outcome::Found;

struct ImproveEngine;

/// The study on its one body.
struct Case<'a> {
    asked: Asked,
    one: OneBody<'a>,
    /// The faces chosen to move.
    chosen: Vec<usize>,
    parabolic: bool,
}

impl<'a> Case<'a> {
    fn new(job: &Job, one: OneBody<'a>) -> Result<Case<'a>, AnalysisError> {
        let mut chosen = one
            .marked(job, IMPROVE.loads[0].id, |faces, _| faces)
            .concat();
        chosen.sort_unstable();
        chosen.dedup();
        if chosen.is_empty() {
            return Err(refuse("no face may move: add Moving Faces"));
        }
        let asked = Asked::of(job.study)?;
        let case = one.case()?;
        let held = case.restraints.iter().flat_map(|r| &r.faces);
        let loaded = case.loads.iter().flat_map(|l| &l.faces);
        if held.chain(loaded).any(|f| chosen.contains(f)) {
            return Err(refuse(
                "a face that may move is held or loaded: such faces stay where they are",
            ));
        }
        Ok(Case {
            asked,
            one,
            chosen,
            parabolic: job.parabolic(),
        })
    }

    /// The faces taken apart on voxels: they carry the movement into the part.
    fn surface(&self, radius: f64, watch: &Watch) -> Result<MovingSurface, AnalysisError> {
        let (asked, body) = (&self.asked, self.one.body());
        let solid = self.one.solid()?;
        let bounds = solid.solid_distance().bounds();
        let cell = on_voxels::cell(asked.voxel, bounds, 0.5 * radius)?;
        let spare = (asked.reach[1] / cell).ceil() as usize + 2;
        let stopped = watch.stopped;
        let space = Space::with_room(solid.clone(), cell, spare, &stopped).map_err(of_space)?;
        let faces = MovingFaces {
            chosen: &self.chosen,
            beside: &[],
            bound: &meeting::bound(body.solid, &solid, &self.chosen, 0.01 * cell),
            fade: 2.0 * radius,
        };
        MovingSurface::of(&space, faces, &stopped).map_err(of_space)
    }

    fn compute(&self, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let asked = &self.asked;
        let case = self.one.case()?;
        let radius = asked.radius(case.mesh.size);
        stage(watch, Stage::Solve)?;
        let surface = self.surface(radius, watch)?;
        let frame = *surface.distance.frame();
        let share = GridLeaf::field("share", Dense::new(frame, surface.moving.clone()));
        let faces: Vec<u32> = self.chosen.iter().map(|f| *f as u32).collect();
        let done = reshape(
            meshed,
            &case,
            &Reshape {
                what: asked.what,
                aim: asked.aim,
                faces: &faces,
                share: &|p: DVec3| share.eval(p),
                reach: asked.reach,
                wall: asked.wall,
                radius,
                steps: asked.rounds,
            },
            watch,
        )?;
        stage(watch, Stage::Stress)?;
        let result = kangal_analysis::compute_on(&done.meshed, &case, watch)?;
        let found = Found {
            asked,
            change: grid::change(&surface, &done.skin, done.farthest),
            done: &done,
            parabolic: self.parabolic,
            density: self.one.body().density.unwrap_or(0.0),
        };
        Ok(found.computed(result))
    }
}

impl OnMesh for ImproveEngine {
    /// Each step is a solution, with one more for its changes.
    fn stages(&self, study: &Study) -> usize {
        3 + Asked::of(study).map_or(1, |a| a.rounds)
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        let case = OneBody::alone(job, solid).and_then(|one| Case::new(job, one));
        case.err()
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        Case::new(job, OneBody::alone(job, solid)?)?.compute(meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let (one, meshed) = OneBody::among(job, meshes, watch)?;
        Case::new(job, one)?.compute(&meshed, watch)
    }
}
