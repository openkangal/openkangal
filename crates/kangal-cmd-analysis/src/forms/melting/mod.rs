// SPDX-License-Identifier: AGPL-3.0-or-later
//! Melting and Sintering study (docs/design/melting-and-sintering.md): what a
//! beam melts, how a layer cools in a vacuum, how two metals bow and how a
//! part of powder shrinks in an oven, by formula. What it asks for and gives is
//! `kangal_model::analysis::MELTING`; it is computed by
//! `kangal_additive::formula`.

mod bed;
mod oven;
mod pool;
mod strip;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Values, MELTING};
use crate::analysis_fields::Fields;
use crate::engines::heat_material::{along, heat_material};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use crate::material::Material;
use kangal_analysis::{AnalysisError, Stage, Watch};

struct MeltingEngine;

const STAGES: usize = 2;
/// 0 °C in K.
const ZERO: f64 = 273.15;
/// mW/(mm·K) in W/(mm·K), and mJ in J.
const MILLI: f64 = 1e-3;

fn refuse(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

/// W/(mm·K) and J/(mm³·K) of `m` at `kelvin`.
fn warmth(m: &Material, kelvin: f64) -> Result<[f64; 2], AnalysisError> {
    let own = heat_material(m, true)?;
    let holds = own.capacity.as_ref().map(|c| c.at(kelvin));
    let holds = holds.ok_or_else(|| refuse(format!("{} has no heat capacity", m.name)))?;
    Ok([MILLI * along(&own, kelvin), MILLI * holds])
}

/// The two ends of a line and `count` places between them.
fn spread([from, to]: [f64; 2], count: usize) -> impl Iterator<Item = f64> {
    let step = (to - from) / (count + 1) as f64;
    (0..=count + 1).map(move |i| from + step * i as f64)
}

impl OnBodies for MeltingEngine {
    fn stages(&self, _: &crate::analysis::Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form().filter(|f| f.of.id == MELTING.id);
        let form = form.ok_or(AnalysisError::BadInput("the settings of the melting"))?;
        let s = &form.settings;
        let [body] = bodies else {
            return Err(refuse(
                "this study takes one body, for its material: leave the others out",
            ));
        };
        let m = body.material.as_deref();
        let m = m.ok_or_else(|| refuse(format!("{} has no material", body.name)))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let values = match s.chosen("what") {
            "bed" => bed::of(s, m)?,
            "strip" => strip::of(s, m)?,
            "oven" => oven::of(s, job.study.course("course"), m)?,
            _ => pool::of(s, m)?,
        };
        Ok(Computed {
            values: Values::Form(values),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
