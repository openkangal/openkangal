// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack Growth study (docs/design/cracks.md, "Crack Growth"): a crack of
//! a size that was found, by formulas. What it asks for and gives is
//! `kangal_model::analysis::CRACK_GROWTH`.

mod loads;
mod outcome;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::words::{is_nothing, opened, under_pressure};
use super::{limit, place, pressure, why};
use crate::analysis::{Settings, Values, CRACK_GROWTH, SOLUTION};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_crack::growth::grow;
use kangal_crack::start::{starts, Start};
use kangal_crack::{Case, Crack, Limit, Place, Shape, Split, Stress, Wall};
use outcome::Found;

struct GrowthEngine;

fn crack(s: &Settings) -> Crack {
    Crack {
        shape: Shape::ALL[s.count("shape")],
        depth: s.get("depth"),
        length: s.get("length"),
        both_sides: s.is_on("both_sides"),
    }
}

fn typed(s: &Settings) -> Wall {
    Wall {
        thickness: s.get("thickness"),
        width: s.get("width"),
        hole: s.get("hole") / 2.0,
    }
}

/// The crack in the wall at `place`, or in one that is typed.
fn case(s: &Settings, place: Option<&Place>, limit: Limit) -> Result<Case, AnalysisError> {
    let crack = crack(s);
    let mut wall = typed(s);
    let Some(p) = place else {
        let stress = Stress::Split(Split {
            membrane: s.get("pull"),
            bending: s.get("bending"),
        });
        return Ok(Case {
            crack,
            wall,
            stress,
            limit,
        });
    };
    if crack.shape.is_at_hole() {
        return Err(why(
            "the formulas for a crack at a hole take the stress far from the hole: type it, or \
             take the quarter ellipse at an edge or the half ellipse at a face, which are pulled \
             by the stress of the case beside the hole",
        ));
    }
    if s.is_on("measured") {
        (wall.thickness, wall.width) = (p.thickness, p.width);
    }
    // One from the side runs into the part along the width.
    if crack.shape == Shape::Edge {
        if s.is_on("measured") {
            (wall.thickness, wall.width) = (p.width, p.thickness);
        }
        return Ok(Case {
            crack,
            wall,
            stress: Stress::even(p.stress.largest()),
            limit,
        });
    }
    Ok(Case {
        crack,
        wall,
        stress: p.stress.clone(),
        limit,
    })
}

/// At which load a crack starts by itself at `place`; none: not asked for.
fn start(
    s: &Settings,
    place: Option<&Place>,
    limit: Limit,
) -> Result<Option<Start>, AnalysisError> {
    let asked = place.filter(|_| s.get("smooth") > 0.0 && s.chosen("shape") != "inside");
    Ok(match asked {
        Some(p) => Some(starts(p, limit, s.get("smooth"))?),
        None => None,
    })
}

impl OnBodies for GrowthEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form().filter(|f| f.of.id == CRACK_GROWTH.id);
        let s = form.ok_or(AnalysisError::BadInput("the settings of the crack"))?;
        let s = s.settings;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let body = &bodies[place::body_of(job, bodies)?];
        let kelvin = job.kelvin();
        let read = match s.chosen("stress") {
            "typed" => None,
            _ => Some(place::read(job, bodies)?),
        };
        let mut case = case(&s, read.as_ref(), limit::limit(body, kelvin)?)?;
        let inside = case.crack.shape == Shape::Embedded;
        let entering = match case.crack.shape.is_at_hole() {
            true => 0.0,
            false => {
                let fed = job.study.input(SOLUTION).filter(|_| read.is_some());
                let from = fed.and_then(|i| job.a.study(i.from));
                let own = pressure::entering(job, bodies, &s, from, inside)?;
                // That of the wall grows with the stress of its case.
                match (s.chosen("enters"), fed) {
                    ("wall", Some(i)) => own * i.factor,
                    _ => own,
                }
            }
        };
        let start = start(&s, read.as_ref(), case.limit)?;
        case.stress = case.stress.opened_by(entering);
        if read.is_none() && is_nothing(&case.stress) {
            return Err(why(
                "nothing acts on the crack: type the pull or the bending of the wall, or take the \
                 stress of a case",
            ));
        }
        let answer = case.answer()?;
        if !(watch.stage)(Stage::Stress) {
            return Err(AnalysisError::Stopped);
        }
        let mut repeat = None;
        let history = if s.is_on("repeats") {
            let depth = match case.crack.shape.is_curved() {
                true => case.crack.depth,
                false => case.wall.thickness,
            };
            let law = limit::law(body, kelvin, depth, s.is_on("held_open"))?;
            let own = repeat.insert(loads::repeat(job.study, &s, law, &case.limit)?);
            Some(grow(&case, &own.growing)?)
        } else {
            None
        };
        let found = Found {
            case: &case,
            place: read.as_ref(),
            answer,
            history,
            repeat: repeat.as_ref(),
            wanted: s.get("wanted"),
            start,
        };
        let said = match entering > 0.0 {
            true => opened(found.values(), entering, s.is_on("repeats")),
            false => {
                let apart = inside || read.is_none();
                under_pressure(found.values(), job.a, job.study, apart)
            }
        };
        Ok(Computed {
            values: Values::Form(said),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}

#[cfg(test)]
mod tests;
