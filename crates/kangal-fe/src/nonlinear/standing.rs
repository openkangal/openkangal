// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is there while: bodies, holds and joints that come and go from stage
//! to stage. The study is gone through in legs, in each of which the same things
//! are there; each has equations of its own. Design:
//! `docs/design/nonlinear.md`, "Things that come and go".

use super::warming::FreeStrain;
use super::{NonlinearError, Study};
use crate::conditions::{Rests, Springs, Supports};
use crate::coupling::Model;
use crate::Problem;
use std::ops::Range;

/// What of the model is there during a stage ([`super::Stage::there`]). Lists
/// may be empty: all is there, held as the model says.
#[derive(Clone, Debug, Default)]
pub struct There {
    /// By body. One that is not there takes its loads, its supports and the
    /// ties and contacts it is in with it.
    pub bodies: Vec<bool>,
    pub ties: Vec<bool>,
    pub contacts: Vec<bool>,
    /// Supports, beds and rests of each body in place of those of the model.
    pub holds: Vec<Holds>,
    /// The free strain at which a body that comes now is without stress. `None`:
    /// that of its places when it comes.
    pub free_at: Vec<Option<f64>>,
}

/// What holds a body from outside.
#[derive(Clone, Debug, Default)]
pub struct Holds {
    pub supports: Supports,
    pub beds: Springs,
    pub rests: Rests,
}

impl There {
    fn has(list: &[bool], i: usize) -> bool {
        list.get(i).copied().unwrap_or(true)
    }

    pub fn body(&self, i: usize) -> bool {
        There::has(&self.bodies, i)
    }

    fn tie(&self, model: &Model, i: usize) -> bool {
        let own = &model.ties[i];
        There::has(&self.ties, i) && self.body(own.first.body) && self.body(own.second.body)
    }

    fn contact(&self, model: &Model, i: usize) -> bool {
        let own = &model.contacts[i];
        There::has(&self.contacts, i) && self.body(own.first.body) && self.body(own.second.body)
    }

    /// The model with what is there. A body that is not keeps its place among
    /// the freedoms and stands still. The contacts all stay, so that they keep
    /// their numbers ([`Stand::parted`]).
    pub(super) fn model(&self, model: &Model) -> Model {
        let mut out = model.clone();
        for (i, body) in out.bodies.iter_mut().enumerate() {
            if let Some(own) = self.holds.get(i) {
                body.supports = own.supports.clone();
                body.beds = own.beds.clone();
                body.rests = own.rests.clone();
            }
            if self.body(i) {
                continue;
            }
            body.beds = Springs::default();
            body.rests = Rests::default();
            body.supports = Supports::default();
            body.floats = false;
            let mut still = Problem::new(body.problem.material);
            let nodes = 0..body.mesh.nodes.len() as u32;
            for node in nodes {
                still.restraints.extend((0..3).map(|dof| crate::Restraint {
                    node,
                    dof,
                    value: 0.0,
                }));
            }
            body.problem = still;
        }
        let mut number = 0..;
        out.ties.retain(|_| {
            let own = number.next();
            own.is_some_and(|i| self.tie(model, i))
        });
        out
    }
}

/// How a leg begins: what has happened to the model before it. By default
/// all is there as it was drawn.
#[derive(Clone, Debug, Default)]
pub(super) struct Stand {
    /// The bodies that are not there.
    pub asleep: Vec<bool>,
    /// The contacts that are not there.
    pub parted: Vec<bool>,
    pub born: Born,
    /// The free strain of each body when it came; it goes over into that of
    /// [`Born::cold`] while the change goes on.
    pub first_cold: Vec<Option<FreeStrain>>,
    /// The bodies that came with this leg: their loads rise.
    pub rising: Vec<bool>,
    /// On all freedoms: stands for what has left, and fades.
    pub push: Vec<f64>,
}

/// What has come or changed so far. A state that is kept has it with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Born {
    /// The displacements the equations of the leg count from, and the factor of
    /// the supports there: so what comes holds the parts as they stand. Empty:
    /// from the model as drawn.
    pub base: Vec<f64>,
    pub moved: f64,
    /// By body, the displacements of its nodes when it came; empty: it was
    /// there from the beginning.
    pub from: Vec<Vec<f64>>,
    /// The free strain at which each body is without stress.
    pub cold: Vec<FreeStrain>,
    /// By body the volume of its points over that without load in the shape it
    /// is counted from ([`super::solid::Solid::ratios`]); may be empty.
    pub ratios: Vec<Vec<f64>>,
}

impl Stand {
    pub fn is_asleep(&self, body: usize) -> bool {
        self.asleep.get(body).copied().unwrap_or(false)
    }

    pub fn is_parted(&self, contact: usize) -> bool {
        self.parted.get(contact).copied().unwrap_or(false)
    }

    /// The part of its loads body `body` takes when the change has come so
    /// far.
    pub fn share(&self, body: usize, comes: f64) -> f64 {
        match self.rising.get(body) {
            Some(true) => comes,
            _ => 1.0,
        }
    }

    /// The displacements of the nodes of `body` when it came.
    pub fn from(&self, body: usize) -> &[f64] {
        self.born.from.get(body).map_or(&[], Vec::as_slice)
    }

    /// The free strain of `body` that is no strain at all.
    pub fn cold(&self, body: usize, comes: f64) -> FreeStrain {
        let last = self.born.cold.get(body).cloned().unwrap_or_default();
        match self.first_cold.get(body) {
            Some(Some(first)) => first.mixed(&last, comes),
            _ => last,
        }
    }

    /// Of a leg in which `there` is there, with what came before it.
    pub fn of(there: &There, model: &Model, born: Born) -> Stand {
        Stand {
            asleep: (0..model.bodies.len()).map(|b| !there.body(b)).collect(),
            parted: (0..model.contacts.len())
                .map(|c| !there.contact(model, c))
                .collect(),
            born,
            ..Stand::default()
        }
    }
}

/// The stages in which the same is there.
pub(super) fn legs(study: &Study) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, stage) in study.stages.iter().enumerate() {
        match out.last_mut() {
            Some(leg) if study.stages[leg.start].there == stage.there => leg.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// The study of one leg: all stages, on `model`, with the loads of the bodies
/// that are there.
pub(super) fn study_of<'m>(study: &Study, there: &There, model: &'m Model) -> Study<'m> {
    let mut loads = study.loads.clone();
    for set in &mut loads {
        for b in (0..model.bodies.len()).filter(|b| !there.body(*b)) {
            if let Some(own) = set.bodies.get_mut(b) {
                own.clear();
            }
            if let Some(own) = set.free_strain.get_mut(b) {
                *own = 0.0;
            }
            if let Some(own) = set.warmed.get_mut(b) {
                own.clear();
            }
        }
    }
    Study {
        model,
        laws: study.laws.clone(),
        large: study.large,
        loads,
        stages: study.stages.clone(),
        control: study.control,
        keep: study.keep,
        watched: study.watched.clone(),
        drag: study.drag,
        eased: study.eased,
        there: Vec::new(),
        puts_right: None,
        uneven: study.uneven.clone(),
        rooms: study.rooms.clone(),
    }
}

/// Refuses what cannot come and go.
pub(super) fn check(study: &Study) -> Result<(), NonlinearError> {
    if study.there.is_empty() {
        return Ok(());
    }
    let model = study.model;
    let bodies = model.bodies.len();
    let fits = |n: usize, all: usize| n == 0 || n == all;
    let sound = study.there.iter().all(|t| {
        fits(t.bodies.len(), bodies)
            && fits(t.ties.len(), model.ties.len())
            && fits(t.contacts.len(), model.contacts.len())
            && fits(t.holds.len(), bodies)
            && fits(t.free_at.len(), bodies)
            && (t.free_at.iter().flatten()).all(|e| e.is_finite() && *e > -0.5)
    });
    let named = |s: &super::Stage| s.there < study.there.len();
    if !sound || !study.stages.iter().all(named) {
        return Err(NonlinearError::Input(
            "what is there in a stage does not fit the model",
        ));
    }
    // A change that has not come to its end cannot be followed by another.
    let ends = |leg: &Range<usize>| study.stages[leg.end - 1].comes == 1.0;
    let whole = |s: &super::Stage| !s.pause || s.comes == 1.0;
    let rises = study.stages.iter().all(|s| (0.0..=1.0).contains(&s.comes));
    if !rises || !legs(study).iter().all(ends) || !study.stages.iter().all(whole) {
        return Err(NonlinearError::Input(
            "a change of what is there ends within its stages",
        ));
    }
    if study.stages.iter().any(|s| s.follow.is_some()) {
        return Err(NonlinearError::NotYet(
            "a way beyond the largest load on which bodies or joints come and go",
        ));
    }
    let leaves = |b: usize| study.there.iter().any(|t| !t.body(b));
    if model.links.iter().any(|l| leaves(l.face.body)) {
        return Err(NonlinearError::NotYet(
            "a body that comes or goes with a bolt, spring, weld or connector on it: faces joined \
             to each other can",
        ));
    }
    if (study.there.iter()).any(|t| (0..bodies).all(|b| !t.body(b))) {
        return Err(NonlinearError::Input("a stage in which no body is there"));
    }
    Ok(())
}
