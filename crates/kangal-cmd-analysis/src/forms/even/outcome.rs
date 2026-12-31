// SPDX-License-Identifier: AGPL-3.0-or-later
//! The body with its faces moved: how far they went, what the stress along them
//! came to, its picture, and what goes on into the part.

use super::Asked;
use crate::analysis::{FormValues, Values, Weight, EVEN};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::{Computed, Outcome, Parts};
use crate::forms::on_voxels::{of_elastic, of_space, refuse};
use crate::implicit::{grid_leaf_name, StoredGrid};
use kangal_analysis::AnalysisError;
use kangal_generate::{
    along, at_points, filled, Aim, FillError, Grown, Growth, GrowthRound, MovingSurface, SpaceError,
};
use kangal_implicit::{BrepDistance, Graph, GridLeaf, Mesh, MeshSpec, Tape};
use kangal_post::von_mises;
use kangal_topology::elastic::{Solver, Tolerance};
use kangal_voxel::Dense;
use std::sync::Arc;

/// The stiffness of empty voxels.
const SOFT: f32 = 1e-6;
/// Less than this part off the largest stress is no gain.
const GAIN: f64 = 0.02;
/// The aim is passed by more than this part.
const PASSED: f64 = 1.05;

pub(super) struct Found<'a> {
    pub(super) asked: &'a Asked,
    pub(super) growth: &'a Growth,
    pub(super) surface: &'a MovingSurface,
    pub(super) grown: &'a Grown,
    /// Of the load cases.
    pub(super) names: &'a [String],
    /// kg/m³.
    pub(super) density: f64,
}

/// The finished body: the exact solid with what the faces moved.
struct Finished {
    change: Dense<f32>,
    mesh: Mesh,
    /// How much of each voxel it fills.
    full: Dense<f32>,
    /// The largest and the mean stress along the faces, once more on this
    /// body, MPa.
    seen: [f64; 2],
}

impl Found<'_> {
    fn finish(
        &self,
        solid: Arc<BrepDistance>,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Finished, AnalysisError> {
        let failed = |e: String| refuse(format!("the body could not be made: {e}"));
        let (lo, hi) = solid.solid_distance().bounds();
        let change = self.surface.change(self.grown);
        let frame = *change.frame();
        let mut graph = Graph::new();
        let moved = GridLeaf::field(grid_leaf_name(0), change.clone());
        let (moved, solid) = (graph.leaf(Arc::new(moved)), graph.leaf(solid));
        let root = graph.add_nodes(solid, moved);
        let root = root.map_err(|e| failed(e.to_string()))?;
        let tape = Tape::new(&graph, root).map_err(|e| failed(e.to_string()))?;
        let margin = glam::DVec3::splat(self.asked.reach[1] + frame.cell);
        let spec = MeshSpec::new(lo - margin, hi + margin, frame.cell);
        let mesh = kangal_implicit::mesh(&tape, &spec).map_err(|e| failed(e.to_string()))?;
        let full = filled(&tape, frame, stopped).map_err(|e| match e {
            FillError::Stopped => AnalysisError::Stopped,
            FillError::Frame(e) => of_space(SpaceError::Frame(e)),
        })?;
        let seen = along(self.growth, &self.grown.surface, &full, stopped).map_err(of_elastic)?;
        Ok(Finished {
            change,
            mesh: mesh.0,
            full,
            seen,
        })
    }

    fn cell(&self) -> f64 {
        self.growth.model.frame.cell
    }

    fn values(&self, body: &Finished) -> FormValues {
        let line = |of: &dyn Fn(&GrowthRound) -> f64| -> Vec<[f64; 2]> {
            let all = self.grown.rounds.iter();
            all.map(|r| [r.number as f64, of(r)]).collect()
        };
        let lines = vec![
            ("largest".to_owned(), line(&|r| r.largest)),
            ("mean".to_owned(), line(&|r| r.mean)),
        ];
        let volume: f64 = body.full.values().iter().map(|f| f64::from(*f)).sum();
        let volume = volume * self.growth.model.frame.cell_volume();
        let first = self.grown.rounds[0];
        let out = FormValues::of(&EVEN)
            .number("after", body.seen[0])
            .number("before", first.largest)
            .number("mean", body.seen[1])
            .number("moved", self.surface.farthest(self.grown))
            .number("added", 100.0 * (volume / first.volume - 1.0))
            .number("mass", 1e-9 * self.density * volume)
            .number("voxel", self.cell())
            .chart("rounds", lines);
        let out = self.verdict(out, body, first);
        match StoredGrid::field(&body.change) {
            Ok(grid) => out.with_body(grid),
            Err(e) => out.say(
                Weight::Warning,
                format!("The body is too large to go into the part: {e}."),
            ),
        }
    }

    fn verdict(&self, mut out: FormValues, body: &Finished, first: GrowthRound) -> FormValues {
        let mut say = |weight, text: String| out = std::mem::take(&mut out).say(weight, text);
        let (before, after) = (first.largest, body.seen[0]);
        let less = 1.0 - after / before;
        if let Some(wanted) = self.missed(after) {
            say(
                Weight::Warning,
                format!(
                    "The largest stress along the faces is {after:.0} MPa where {wanted:.0} were \
                     asked for: let the faces go farther, or compute more rounds."
                ),
            );
        }
        if less > GAIN {
            say(
                Weight::Good,
                format!(
                    "The largest stress along the faces fell from {before:.1} to {after:.1} MPa, \
                     by {:.0} %.",
                    100.0 * less
                ),
            );
        } else {
            say(
                Weight::Note,
                format!(
                    "The largest stress along the faces is {after:.1} MPa and was {before:.1}: \
                     moving them helps little here."
                ),
            );
        }
        if self.surface.farthest(self.grown) > 0.95 * self.asked.farthest() {
            say(
                Weight::Note,
                "The faces went as far as they may: farther may bring more.".into(),
            );
        }
        say(
            Weight::Note,
            format!(
                "Stresses are means over {:.2} mm on voxels of {:.2} mm: put the body into the \
                 part and check it.",
                self.growth.radius,
                self.cell()
            ),
        );
        out
    }

    /// The stress asked for, when `after` passes it.
    fn missed(&self, after: f64) -> Option<f64> {
        match self.asked.aim {
            Aim::Stress(wanted) => (after > PASSED * wanted).then_some(wanted),
            Aim::Even => None,
        }
    }

    /// The body as a picture, with a step for each load case.
    fn fields(
        &self,
        body: Finished,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Fields, AnalysisError> {
        let g = self.growth;
        let solver = Solver::new(&g.model, &[g.material]).map_err(of_elastic)?;
        let share = [body.full.values().iter().map(|f| f.max(SOFT)).collect()];
        let mut ready = solver.prepare(&share, stopped).map_err(of_elastic)?;
        let mut steps = Vec::new();
        for (n, load) in (1u32..).zip(&g.loads) {
            let u = ready.solve(load, None, Tolerance::default(), stopped);
            let u = u.map_err(of_elastic)?;
            let at = &body.mesh.positions;
            let own = at_points(&g.model, &solver, &u, &body.full, g.material, at);
            steps.push(Step {
                at: f64::from(n),
                displacement: own.displacement,
                von_mises: own.stress.iter().map(von_mises).collect(),
                stress: own.stress,
                ..Step::default()
            });
        }
        Ok(Fields {
            skin: Arc::new(Skin {
                nodes: body.mesh.positions,
                triangles: body.mesh.triangles,
                parabolic: false,
                faces: Vec::new(),
            }),
            steps,
        })
    }

    pub(super) fn computed(
        self,
        solid: Arc<BrepDistance>,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Outcome {
        let body = self.finish(solid, stopped)?;
        let values = Values::Form(self.values(&body));
        let elements = body.full.values().iter().filter(|f| **f > 0.0).count();
        let mut notes = vec!["computed on voxels, not on the mesh of the part".to_owned()];
        if self.names.len() > 1 {
            notes.push(format!(
                "the largest stress of these loads, one at a time: {}",
                self.names.join(", ")
            ));
        }
        Ok(Computed {
            values,
            elements,
            meshes: Vec::new(),
            parts: Parts {
                notes,
                ..Parts::default()
            },
            fields: self.fields(body, stopped)?,
        })
    }
}
