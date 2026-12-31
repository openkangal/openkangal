// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conductor that came out: its surface for the part, its temperatures, and
//! how far it can be trusted.

use crate::analysis::{FormValues, Values, Weight, HEAT_PATH};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{Computed, Outcome, Parts};
use crate::forms::on_voxels::of_elastic;
use crate::forms::shape::finished::{skin, Finished};
use kangal_analysis::AnalysisError;
use kangal_generate::at_points;
use kangal_implicit::{BrepDistance, Mesh};
use kangal_topology::elastic::{Displacements, Solver};
use kangal_topology::{heat, Cell, Problem};
use std::sync::Arc;

/// What a round showed: the material left (%), and how many times as warm the
/// heated places are as in the full body.
pub(super) struct RoundSeen {
    pub(super) left: f64,
    pub(super) warmer: f64,
}

pub(super) struct Found<'a> {
    pub(super) problem: &'a Problem,
    pub(super) done: &'a kangal_topology::Outcome,
    /// The full body.
    pub(super) full: &'a Displacements,
    pub(super) rounds: &'a [RoundSeen],
    /// Voxels.
    pub(super) smooth: f64,
    /// kg/m³.
    pub(super) density: f64,
    /// K.
    pub(super) cold: f64,
}

impl Found<'_> {
    /// The hottest place of the voxels `takes` accepts, K.
    fn hottest(&self, solver: &Solver, u: &Displacements, takes: impl Fn(usize) -> bool) -> f64 {
        let model = &self.problem.model;
        let rises = heat::rises(solver, model, u);
        let own = (0..self.problem.cells.len()).filter(|e| takes(*e));
        let nodes = own.flat_map(|e| model.corner_nodes(e));
        self.cold + nodes.map(|n| rises[n]).fold(f64::NEG_INFINITY, f64::max)
    }

    fn values(&self, body: &Finished, solver: &Solver) -> FormValues {
        let density = self.done.density.values();
        let hottest = |u: Option<&Displacements>| {
            u.map_or(f64::NAN, |u| self.hottest(solver, u, |e| density[e] >= 0.5))
        };
        let full = self.hottest(solver, self.full, |e| self.problem.cells[e] != Cell::Empty);
        let mean = body.seen.compliance.first().map_or(f64::NAN, |c| c[1]);
        let line = |of: &dyn Fn(&RoundSeen) -> f64| -> Vec<[f64; 2]> {
            let all = (1u32..).zip(self.rounds);
            all.map(|(n, r)| [f64::from(n), of(r)]).collect()
        };
        let lines = vec![
            ("material left, %".to_owned(), line(&|r| r.left)),
            (
                "times as warm as the full body, %".to_owned(),
                line(&|r| 100.0 * r.warmer),
            ),
        ];
        let out = FormValues::of(&HEAT_PATH)
            .number("mass", 1e-9 * self.density * body.volume)
            .number("volume", 100.0 * body.seen.volume[1])
            .number("hottest", hottest(self.done.answers.first()))
            .number("hottest_full", full)
            .number("warmer", mean / self.full.compliance)
            .number("rounds", self.done.rounds as f64)
            .number("voxel", self.problem.model.frame.cell)
            .chart("rounds", lines);
        let out = body.verdict(out, self.problem, self.done);
        let out = out.say(
            Weight::Note,
            "Heat only goes through the material here: nothing leaves by its new faces, and it \
             conducts as at room temperature. Put the body into the part and check it in a study \
             of heat.",
        );
        body.kept(out)
    }

    fn fields(&self, mesh: Mesh, solver: &Solver) -> Fields {
        let p = self.problem;
        let steps = self.done.answers.iter().map(|u| {
            let own = at_points(
                &p.model,
                solver,
                u,
                &self.done.density,
                p.material,
                &mesh.positions,
            );
            let warm = own.displacement.iter().map(|w| self.cold + w.x);
            Step {
                temperature: warm.collect(),
                ..Step::default()
            }
        });
        let steps = steps.collect();
        let skin = skin(mesh);
        Fields { skin, steps }
    }

    pub(super) fn computed(
        self,
        solid: Arc<BrepDistance>,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Outcome {
        let p = self.problem;
        let body = Finished::of(p, self.done, self.smooth, solid, stopped)?;
        let solver = Solver::new(&p.model, &[p.material]).map_err(of_elastic)?;
        let values = Values::Form(self.values(&body, &solver));
        let free = p.cells.iter().filter(|c| **c != Cell::Empty);
        Ok::<_, AnalysisError>(Computed {
            values,
            elements: free.count(),
            meshes: Vec::new(),
            parts: Parts {
                notes: vec!["computed on voxels, not on the mesh of the part".into()],
                ..Parts::default()
            },
            fields: self.fields(body.mesh, &solver),
        })
    }
}
