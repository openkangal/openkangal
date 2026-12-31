// SPDX-License-Identifier: AGPL-3.0-or-later
//! A static study of a detail whose cut faces move as a coarse study of the
//! whole part says (docs/design/details.md).

use super::{Fed, Job};
use crate::analysis::{Item, Load, Restraint, Study, CUT_FROM, FREE_PART, TEMPERATURE};
use crate::analysis_case::faces;
use crate::build::Shape;
use kangal_analysis::detail::{Coarse, CutCheck, Detail, Lacking};
use kangal_analysis::{structure, AnalysisError, Meshed, Reaction, StaticResult};
use std::mem::discriminant;
use std::sync::Arc;

/// The parts of the stress on the cut up to which it is good, and in doubt.
const GOOD: f64 = 0.05;
const DOUBT: f64 = 0.15;
/// The same of the force and the moment.
const BALANCED: f64 = 0.02;
/// How far from what the coarse body lacks a cut must stand, in its sizes.
const FAR: f64 = 10.0;

fn refused(why: String) -> AnalysisError {
    AnalysisError::Condition(why)
}

/// The study the detail is cut out of, with its result.
fn coarse<'j>(job: &'j Job) -> Option<&'j Fed<'j>> {
    job.fed.iter().find(|f| f.input.what == CUT_FROM)
}

fn cut_faces(study: &Study) -> impl Iterator<Item = &Item<Restraint>> {
    study.restraints.iter().filter(|r| r.what.is_of_a_cut())
}

/// Is it a study of a detail?
pub(super) fn is_one(job: &Job) -> bool {
    coarse(job).is_some() || cut_faces(job.study).next().is_some()
}

/// Refuses cut faces without a coarse study and one without cut faces.
pub(super) fn is_whole(job: &Job) -> Result<(), AnalysisError> {
    match (coarse(job), cut_faces(job.study).next()) {
        (None, Some(face)) => Err(refused(format!(
            "{} moves as in another study: choose it in the row Detail cut out of of {}",
            face.name, job.study.name
        ))),
        (Some(fed), None) => Err(refused(format!(
            "it is a detail of {}, but none of its faces is on the cut: add a Cut Face of a Detail",
            job.a.study(fed.input.from).map_or("", |s| &s.name)
        ))),
        _ => Ok(()),
    }
}

/// Several bodies are all in every study of an analysis, so none of them is a
/// piece of another.
pub(super) fn refuse_bodies(job: &Job) -> Result<(), AnalysisError> {
    match is_one(job) {
        false => Ok(()),
        true => Err(refused(
            "a detail is a body of a part whose studies look at one body each: this analysis is \
             about several bodies together"
                .into(),
        )),
    }
}

/// The cut of a detail.
pub(super) struct Cut<'j> {
    job: &'j Job<'j>,
    from: &'j Study,
    whole: &'j Shape,
    detail: &'j Shape,
    coarse: Coarse<'j>,
    faces: Vec<usize>,
    /// Which of the restraints that hold faces are on the cut.
    held: Vec<bool>,
}

impl<'j> Cut<'j> {
    /// `None`: `job` is about no detail. `solid` is that of the detail.
    pub(super) fn of(job: &'j Job<'j>, solid: &'j Shape) -> Result<Option<Cut<'j>>, AnalysisError> {
        const NONE: AnalysisError = AnalysisError::BadInput("the result of the coarse study");
        is_whole(job)?;
        let Some(fed) = coarse(job) else {
            return Ok(None);
        };
        let from = job.a.study(fed.input.from).ok_or(NONE)?;
        let whole = job.source.solid(job.a.mesh_of(from).body).ok_or(NONE)?;
        if std::ptr::eq(whole, solid) {
            return Err(refused(format!(
                "{} is about the same body as {}: give the mesh of the detail a body of its own",
                job.study.name, from.name
            )));
        }
        let step = fed.fields.steps.last().ok_or(NONE)?;
        let on_faces = crate::point_holds::on_faces(job.study);
        let faces = cut_faces(job.study)
            .flat_map(|r| faces(solid, &job.a.with_groups(&r.supports, &r.groups)))
            .collect();
        Ok(Some(Cut {
            job,
            from,
            whole,
            detail: solid,
            coarse: Coarse {
                solid: &whole.solid,
                meshed: job.mesh_from(from.id).ok_or(NONE)?,
                displacement: &step.displacement,
                stress: &step.stress,
            },
            faces,
            held: on_faces.map(|r| r.what.is_of_a_cut()).collect(),
        }))
    }

    fn on<'s>(&'s self, meshed: &'s Meshed) -> Detail<'s> {
        Detail {
            solid: &self.detail.solid,
            meshed,
            cut: &self.faces,
        }
    }

    /// The motions of the cut on the mesh of the detail.
    pub(super) fn load(&self, on: &[&Meshed]) -> Result<structure::Load, AnalysisError> {
        let moves: Result<Vec<_>, _> = on.iter().map(|m| self.coarse.moves(self.on(m))).collect();
        Ok(structure::Load::Carried {
            moves: Arc::new(moves?),
        })
    }

    /// What is to know of the cut after `r` was computed on `meshed`.
    pub(super) fn told(
        &self,
        meshed: &Meshed,
        r: &StaticResult,
    ) -> Result<Vec<String>, AnalysisError> {
        let detail = self.on(meshed);
        let own = r.reactions.iter().zip(&self.held);
        let held: Vec<Reaction> = own.filter(|(_, cut)| **cut).map(|(r, _)| *r).collect();
        let mut out = said(&self.from.name, &self.coarse.check(detail, r, &held)?);
        let lacking = self.coarse.lacking(detail)?;
        out.extend(lacking.map(|l| not_there(&self.from.name, &l)));
        let missing = self.left_behind(detail)?;
        if !missing.is_empty() {
            out.push(format!(
                "These act on this piece in {} and have nothing like them here: {}",
                self.from.name,
                missing.join(", ")
            ));
        }
        Ok(out)
    }

    /// The loads and supports of the coarse study that act on the detail and
    /// are not in its study.
    fn left_behind(&self, detail: Detail) -> Result<Vec<String>, AnalysisError> {
        let (a, study) = (self.job.a, self.job.study);
        let mut out = Vec::new();
        for l in self.from.loads.iter().filter(|l| !l.what.is_zero()) {
            let same = |own: &Item<Load>| match (&own.what, &l.what) {
                (Load::Form(own), Load::Form(l)) => own.of.id == l.of.id,
                (own, l) => discriminant(own) == discriminant(l),
            };
            if l.what.is_form(FREE_PART.id) || study.loads.iter().any(same) {
                continue;
            }
            let on = faces(self.whole, &a.with_groups(&l.supports, &l.groups));
            if on.is_empty() && l.supports.is_empty() || self.coarse.touches(detail, &on)? {
                out.push(l.name.clone());
            }
        }
        for r in &self.from.restraints {
            let same = |own: &Item<Restraint>| discriminant(&own.what) == discriminant(&r.what);
            let on = faces(self.whole, &a.with_groups(&r.supports, &r.groups));
            if !study.restraints.iter().any(same) && self.coarse.touches(detail, &on)? {
                out.push(r.name.clone());
            }
        }
        if self.from.input(TEMPERATURE).is_some() && study.input(TEMPERATURE).is_none() {
            out.push("the temperatures of a study of heat".into());
        }
        Ok(out)
    }
}

/// The two checks of the cut and what follows from them.
fn said(from: &str, c: &CutCheck) -> Vec<String> {
    let part = |v: Option<f64>| match v {
        Some(v) => format!("{:.1} %", 100.0 * v),
        None => "nothing".to_owned(),
    };
    let mut out = vec![format!(
        "On the cut the force is {}, the moment {} and the stress {} off those of {from}",
        part(c.force),
        part(c.moment),
        part(c.stress)
    )];
    let stress = c.stress.unwrap_or(0.0);
    let carried = c.force.unwrap_or(0.0).max(c.moment.unwrap_or(0.0));
    if stress > DOUBT {
        out.push(format!(
            "The cut stands too near to the detail, or the detail is much softer or stiffer than \
             what stands there in {from}: cut farther away, or give the body of {from} its shape"
        ));
    } else if stress > GOOD || carried > BALANCED {
        out.push(
            "What the cut carries is in doubt: see whether the stress at the detail stays when it \
             is cut farther away"
                .to_owned(),
        );
    }
    out
}

/// The coarse body has not all faces of the detail. Known by hand for a hole
/// in a plate: 269 MPa instead of 300 at five radii, 291 at ten.
fn not_there(from: &str, l: &Lacking) -> String {
    let times = l.away / l.size.max(f64::MIN_POSITIVE);
    let ends = match times < FAR {
        true => "The stress comes out too low, however well the forces on the cut agree",
        false => "The cut is far enough away for a stress a few percent too low",
    };
    format!(
        "{} faces of this detail are not in the body of {from}, whose motions know nothing of \
         them. {ends}: a hole in a plate gives 269 instead of 300 MPa when it is cut out at five \
         times its radius, and 291 at ten times. Here it is {times:.1} times. Put them into the \
         body of {from}, then three times are enough",
        l.faces.len()
    )
}
