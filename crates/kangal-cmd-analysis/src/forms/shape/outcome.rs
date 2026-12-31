// SPDX-License-Identifier: AGPL-3.0-or-later
//! The body that came out: its surface for the part, its picture, and how far
//! it can be trusted.

use super::finished::{skin, Finished};
use super::{Asked, RoundSeen};
use crate::analysis::{FormCell, FormValues, Line, Values, Weight, SHAPE};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{Computed, Outcome, Parts};
use crate::forms::on_voxels::of_elastic;
use crate::forms::shape::of_topology;
use kangal_analysis::AnalysisError;
use kangal_generate::at_points;
use kangal_implicit::{BrepDistance, Mesh};
use kangal_post::von_mises;
use kangal_topology::elastic::Solver;
use kangal_topology::{tones_of, Cell, Problem};
use std::sync::Arc;

/// The smooth body swinging this much slower than the voxels is reported.
const SLOWER: f64 = 0.05;

pub(super) struct Found<'a> {
    pub(super) asked: &'a Asked,
    pub(super) problem: &'a Problem,
    pub(super) done: &'a kangal_topology::Outcome,
    /// The compliance of the full body under each load, N mm.
    pub(super) full: &'a [f64],
    pub(super) names: &'a [String],
    pub(super) rounds: &'a [RoundSeen],
    /// kg/m³.
    pub(super) density: f64,
}

/// N mm to J.
fn joule(v: f64) -> f64 {
    v / 1000.0
}

/// Something of every round, over their numbers.
fn line(rounds: &[RoundSeen], of: impl Fn(&RoundSeen) -> f64) -> Vec<[f64; 2]> {
    let all = (1u32..).zip(rounds);
    all.map(|(n, r)| [f64::from(n), of(r)]).collect()
}

impl Found<'_> {
    fn rows(&self, body: &Finished) -> Vec<Vec<FormCell>> {
        let each = self.names.iter().zip(self.full);
        let own = body.seen.compliance.iter().zip(&body.seen.stress);
        let row = |((name, full), (c, s)): ((&String, &f64), (&[f64; 2], &[f64; 2]))| {
            vec![
                FormCell::from(name.clone()),
                FormCell::from(joule(*full)),
                FormCell::from(joule(c[0])),
                FormCell::from(joule(c[1])),
                FormCell::from(s[1]),
            ]
        };
        each.zip(own).map(row).collect()
    }

    fn chart(&self) -> Vec<Line> {
        let left = line(self.rounds, |r| r.left);
        let full = self.done.full_tones.first().copied().unwrap_or(1.0);
        let reached = match self.asked.swings() {
            true => (
                "lowest frequency of that of the full body, %".to_owned(),
                line(self.rounds, |r| 100.0 * r.tone.unwrap_or(0.0) / full),
            ),
            false => (
                "times as soft as the full body, %".to_owned(),
                line(self.rounds, |r| 100.0 * r.softer),
            ),
        };
        vec![("material left, %".to_owned(), left), reached]
    }

    /// `tones`: the natural frequencies of the finished body, Hz.
    fn values(&self, body: &Finished, tones: &[f64]) -> FormValues {
        let out = FormValues::of(&SHAPE)
            .number("mass", 1e-9 * self.density * body.volume)
            .number("volume", 100.0 * body.seen.volume[1])
            .number("rounds", self.done.rounds as f64)
            .number("voxel", self.problem.model.frame.cell)
            .chart("rounds", self.chart());
        let out = body.verdict(out, self.problem, self.done);
        let out = match self.asked.swings() {
            true => self.swinging(out, tones),
            false => self.loaded(out, body),
        };
        body.kept(out)
    }

    /// What it does under its loads.
    fn loaded(&self, out: FormValues, body: &Finished) -> FormValues {
        let own = body.seen.compliance.iter().zip(self.full);
        // A case without a load on the body has no compliance to compare.
        let softer = own
            .filter(|(_, full)| **full != 0.0)
            .map(|(c, full)| c[1] / full)
            .fold(0.0, kangal_field::larger);
        let stress = body.seen.stress.iter().map(|s| s[1]);
        let stress = stress.fold(0.0, kangal_field::larger);
        let mut out = out
            .number("softer", softer)
            .number("max_von_mises", stress)
            .table("cases", self.rows(body));
        if let Some(most) = self.asked.stress().filter(|most| stress > 1.05 * most) {
            let text = format!("The body reaches {stress:.0} MPa where {most:.0} were asked for.");
            out = out.say(Weight::Warning, text);
        }
        out.say(
            Weight::Note,
            "Stresses on voxels are rough: put the body into the part and check it.",
        )
    }

    /// How it swings.
    fn swinging(&self, out: FormValues, tones: &[f64]) -> FormValues {
        let own = self.done.full_tones.iter().zip(&self.done.tones).zip(tones);
        let row = |(n, ((full, voxels), body)): (u32, ((&f64, &f64), &f64))| {
            let all = [f64::from(n), *full, *voxels, *body];
            all.map(FormCell::from).to_vec()
        };
        let mut out = out.table("tones", (1u32..).zip(own).map(row).collect());
        if let (Some(full), Some(own)) = (self.done.full_tones.first(), tones.first()) {
            out = out.number("tone_full", *full).number("tone", *own);
            let voxels = self.done.tones.first().copied().unwrap_or(0.0);
            if *own < (1.0 - SLOWER) * voxels {
                let text = format!(
                    "Smoothing brought the lowest frequency from {voxels:.4} to {own:.4} Hz: smooth \
                     less, or use smaller voxels."
                );
                out = out.say(Weight::Warning, text);
            }
        }
        out.say(
            Weight::Note,
            "Frequencies of the part at rest: loads, weight and turning do not count. The \
             pictures show how it swings with a largest way of 1 mm; their stresses go with that.",
        )
    }

    /// The body as a picture, with a step for each load case.
    fn fields(&self, mesh: Mesh) -> Result<Fields, AnalysisError> {
        let p = self.problem;
        let solver = Solver::new(&p.model, &[p.material]).map_err(of_elastic)?;
        let steps = (1u32..).zip(&self.done.answers).map(|(n, u)| {
            let own = at_points(
                &p.model,
                &solver,
                u,
                &self.done.density,
                p.material,
                &mesh.positions,
            );
            Step {
                at: f64::from(n),
                displacement: own.displacement,
                von_mises: own.stress.iter().map(von_mises).collect(),
                stress: own.stress,
                ..Step::default()
            }
        });
        let steps = steps.collect();
        let skin = skin(mesh);
        Ok(Fields { skin, steps })
    }

    pub(super) fn computed(
        self,
        solid: Arc<BrepDistance>,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Outcome {
        let smooth = self.asked.made.smooth;
        let body = Finished::of(self.problem, self.done, smooth, solid, stopped)?;
        let tones = match self.asked.swings() {
            true => tones_of(self.problem, &body.filled, stopped).map_err(of_topology)?,
            false => Vec::new(),
        };
        let values = Values::Form(self.values(&body, &tones));
        let free = self.problem.cells.iter().filter(|c| **c != Cell::Empty);
        Ok(Computed {
            values,
            elements: free.count(),
            meshes: Vec::new(),
            parts: Parts {
                notes: vec!["computed on voxels, not on the mesh of the part".into()],
                ..Parts::default()
            },
            fields: self.fields(body.mesh)?,
        })
    }
}
