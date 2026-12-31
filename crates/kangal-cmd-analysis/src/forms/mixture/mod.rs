// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres in Resin study (docs/design/mixtures.md): a resin with fibres, a
//! cloth in it, or a metal of grains as one even material, by formula. What it
//! asks for and gives is `kangal_model::analysis::MIXTURE`; it is computed by
//! `kangal_mixture`.

mod asked;
mod layers;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Values, MIXTURE};
use crate::analysis_fields::Fields;
use crate::engines::{elastic, BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use crate::forms::cell::warmth::{conductivity, growth};
use crate::material::Material;
use asked::{cloth, fibre, inclusions, lying};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_matdata::ROOM_TEMPERATURE;
use kangal_mixture::{fibre_of, grains, Cloth, Constants, Stuff};
use outcome::{Found, Mixed};

struct MixtureEngine;

const STAGES: usize = 2;

fn refuse(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

/// The material of the body as the resin, the same in every direction.
fn resin(m: &Material) -> Result<Stuff, AnalysisError> {
    let own = elastic(m);
    let own = Stuff::new(&Constants::even(own.young, own.poisson), m.density);
    let own =
        own.ok_or_else(|| refuse(format!("the stiffness of {} is that of no body", m.name)))?;
    let along = growth(m).map(|a| [a; 3]);
    Ok(own
        .growing(along)
        .conducting(conductivity(m).map(|k| [k; 3])))
}

fn impossible() -> AnalysisError {
    refuse(
        "no body has the stiffness typed for the fibre: check its Poisson's ratio and shear moduli",
    )
}

/// Fibres, and what they do to a wall whose layers were typed.
fn of_fibres(job: &Job, s: &Settings, m: &Material) -> Result<Found, AnalysisError> {
    let (resin, fibre) = (resin(m)?, fibre(s)?);
    let own = inclusions(s, [fibre.density, resin.density]);
    let one_way = own.mixed(&resin, &fibre).ok_or_else(impossible)?;
    let lying = lying(s)?;
    let whole = lying.mean(&one_way).ok_or_else(impossible)?;
    let mut found = Found::of(vec![Mixed::new("Mixture", own.share, whole)?]);
    found.wall = layers::wall(job.study, &one_way)?;
    found.fibre_share = Some(own.share);
    found.said_of_fibres(&own, &lying);
    Ok(found)
}

fn of_cloth(s: &Settings, m: &Material) -> Result<Found, AnalysisError> {
    let (resin, fibre) = (resin(m)?, fibre(s)?);
    let own = cloth(s, [fibre.density, resin.density]);
    let layer = |c: &Cloth| {
        let own = c.layer(&resin, &fibre);
        own.map_err(|e| refuse(e.to_string()))
    };
    let mut lines = Vec::new();
    if own.wave > 0.0 {
        lines.push(Mixed::new("Waving freely", own.share, layer(&own)?)?);
    }
    let straight = Cloth { wave: 0.0, ..own };
    lines.push(Mixed::new(
        "Straight threads",
        own.share,
        layer(&straight)?,
    )?);
    let mut found = Found::of(lines);
    found.fibre_share = Some(own.share);
    found.said_of_cloth(&own);
    Ok(found)
}

fn of_grains(m: &Material) -> Result<Found, AnalysisError> {
    let own = m.full_data();
    if own.elasticity.as_ref().is_none_or(|e| e.is_isotropic()) {
        return Err(refuse(format!(
            "{} is the same in every direction: give the body the constants of one crystal, as a \
             material with directions",
            m.name
        )));
    }
    let c = own.stiffness_at(ROOM_TEMPERATURE);
    let c = c.map_err(|e| refuse(format!("{}: {e}", m.name)))?;
    let crystal = Constants::of(&asked::from_angles(&c)).ok_or_else(impossible)?;
    let all = grains(&crystal).ok_or_else(impossible)?;
    let (alpha, k) = (growth(m), conductivity(m));
    let names = ["Even stress", "Mean of both", "Even strain"];
    let mut lines = Vec::new();
    for (name, [young, poisson]) in names.into_iter().zip(all.constants()) {
        let one = Stuff::new(&Constants::even(young, poisson), m.density);
        let one = one.ok_or_else(impossible)?;
        let one = one
            .growing(alpha.map(|a| [a; 3]))
            .conducting(k.map(|k| [k; 3]));
        lines.push(Mixed::new(name, 1.0, one)?);
    }
    let mut found = Found::of(lines);
    found.wanted = 1;
    found.said_of_grains(&own);
    Ok(found)
}

fn of_tests(s: &Settings, m: &Material) -> Result<Found, AnalysisError> {
    let resin = resin(m)?;
    let share = 0.01 * s.get("share");
    let ply = ["ply_1", "ply_2", "ply_poisson", "ply_12", "ply_23"].map(|id| s.get(id));
    let own = fibre_of(&resin, share, &ply).ok_or_else(|| {
        refuse(
            "no fibre in this resin gives the values of the ply: check them, the share of fibre \
             and the resin",
        )
    })?;
    let whole = Stuff::new(&Constants::round(ply), 0.0).ok_or_else(impossible)?;
    let mut found = Found::of(vec![Mixed::new("Ply as tested", share, whole)?]);
    found.fibre_share = Some(share);
    found.found = Some(own);
    found.said_of_tests(&own);
    Ok(found)
}

impl OnBodies for MixtureEngine {
    fn stages(&self, _: &crate::analysis::Study) -> usize {
        STAGES
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form().filter(|f| f.of.id == MIXTURE.id);
        let s = form.ok_or(AnalysisError::BadInput("the settings of the mixture"))?;
        let s = s.settings;
        let [body] = bodies else {
            return Err(refuse(
                "a mixture has one body, whose material is the resin: leave the others out",
            ));
        };
        let m = body.material.as_deref();
        let m = m.ok_or_else(|| refuse(format!("{} has no material", body.name)))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let what = s.chosen("what");
        if what != "fibres" && layers::are_typed(job.study) {
            return Err(refuse(
                "layers are only taken for fibres in resin: leave Fibre Layers out",
            ));
        }
        let found = match what {
            "cloth" => of_cloth(&s, m)?,
            "grains" => of_grains(m)?,
            "tests" => of_tests(&s, m)?,
            _ => of_fibres(job, &s, m)?,
        };
        Ok(Computed {
            values: Values::Form(found.values()),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
