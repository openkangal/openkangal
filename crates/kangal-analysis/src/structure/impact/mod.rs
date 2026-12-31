// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blows and drops of solids: bodies with speeds that meet each other and
//! rigid floors, or one structure that falls from a height
//! (docs/design/impact.md).
//!
//! Bodies touch where they meet, without being asked; bonded joints keep
//! them together, and joints that can open need nothing. Restraints hold
//! faces at rest. `links.rs`, `welds.rs`: joints without elements;
//! `carried.rs`: what they carried. `problem.rs` hands all this to `kangal-impact`, `outcome.rs`
//! puts the results of the bodies one after the other.

mod carried;
mod links;
mod outcome;
mod problem;
mod welds;

pub use kangal_impact::{
    hand, Balance, Doubt, Drop, DropReport, End, Ending, Energies, Failure, Floor, HistoryPoint,
    LinkBreak, LinkMost, Peak, Progress, Sliding, Spin, Through, Trust, Verdict,
};

use super::check::check;
use super::closed::{paths, told_in_blow};
use super::nonlinear::Behaviour;
use super::{BodyRange, Fastened, JointResult, Load, Structure};
use crate::compute::start;
use crate::off_face::{self, Own};
use crate::{AnalysisError, Meshed, StaticResult, Watch};
use glam::DVec3;
use kangal_fe::nonlinear::too_stiff;
use kangal_impact::{run, ImpactError};
pub use kangal_response::Curve;

/// How a body goes into an impact.
#[derive(Clone, Debug, Default)]
pub struct Moving {
    pub behaviour: Behaviour,
    /// mm/s, at the start.
    pub velocity: DVec3,
    /// It also turns.
    pub spin: Option<Spin>,
    /// When its elements break.
    pub failure: Failure,
}

/// The state everything is in before it flies: that of a static result with
/// the same bodies, meshes and joints.
#[derive(Clone, Debug)]
pub struct Before {
    /// mm, body after body.
    pub displacement: Vec<DVec3>,
    /// The pull of each joint that is a bolt, N.
    pub tensions: Vec<Option<f64>>,
}

impl Before {
    pub fn of(state: &super::StructureResult) -> Before {
        Before {
            displacement: state.field.displacement.clone(),
            tensions: state.joints.iter().map(|j| j.tension).collect(),
        }
    }
}

/// When a joint breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointBreak {
    /// A bolt, or each spot of a row.
    Each(LinkBreak),
    /// A seam: the force on each mm of it, whichever way it goes, N/mm, and
    /// the energy each mm takes, N.
    Seam { force: f64, energy: f64 },
}

/// What an impact has beside the structure.
#[derive(Clone, Debug)]
pub struct Impact {
    /// One per body.
    pub bodies: Vec<Moving>,
    pub floors: Vec<Floor>,
    /// Between the bodies.
    pub friction: f64,
    /// All friction, also that of floors, is less while faces slide.
    pub sliding: Option<Sliding>,
    /// A body touches itself where it folds.
    pub itself: bool,
    /// The numbers of the bodies that do not bend.
    pub rigid: Vec<usize>,
    /// Small elements may get this part of the mass of their body more, for longer
    /// steps.
    pub added: f64,
    pub end: End,
    /// Loads with their factor over the time, s.
    pub loads: Vec<(Load, Curve)>,
    /// Everything falls this way, mm/s².
    pub gravity: DVec3,
    /// Of each restraint how its displacements come over the time, s, as a factor;
    /// none, or shorter than the restraints: they are held at rest.
    pub moved: Vec<Option<Curve>>,
    /// Points of the history and kept states over the time.
    pub samples: usize,
    /// They are no further apart than this, s.
    pub every: Option<f64>,
    pub frames: usize,
    /// Body and place of the points the history follows.
    pub watched: Vec<(usize, DVec3)>,
    /// It starts from this; `None`: free of stress.
    pub before: Option<Before>,
    /// Bolts and welds that break, by the number of their joint.
    pub breaks: Vec<(usize, JointBreak)>,
}

impl Impact {
    pub fn new(bodies: Vec<Moving>, end: End) -> Impact {
        Impact {
            bodies,
            floors: Vec::new(),
            friction: 0.0,
            sliding: None,
            itself: false,
            rigid: Vec::new(),
            added: 0.0,
            end,
            loads: Vec::new(),
            gravity: DVec3::ZERO,
            moved: Vec::new(),
            samples: 200,
            every: None,
            frames: 20,
            watched: Vec::new(),
            before: None,
            breaks: Vec::new(),
        }
    }
}

/// A kept state.
#[derive(Clone, Debug)]
pub struct ImpactStep {
    /// s.
    pub time: f64,
    /// Displacement and true stress of all bodies together, the skin without
    /// broken elements.
    pub field: StaticResult,
    pub velocity: Vec<DVec3>,
    /// The equivalent plastic strain at each node.
    pub plastic_strain: Vec<f64>,
    /// For each element, body after body, whether it is whole.
    pub whole: Vec<bool>,
}

#[derive(Clone, Debug)]
pub struct ImpactResult {
    pub history: Vec<HistoryPoint>,
    pub steps: Vec<ImpactStep>,
    /// The largest equivalent stress over all steps in time at each node,
    /// MPa, on the state of the last kept step.
    pub most: StaticResult,
    /// The largest of an element, where, and when (s).
    pub largest: (Peak, f64),
    pub ending: Ending,
    pub bodies: Vec<BodyRange>,
    pub verdict: Verdict,
    /// The energy that is missing or too much; its text has it in J and in
    /// per cent.
    pub balance: Balance,
    /// The same of those that are one link each, along its axes (N, N mm, s).
    pub links: Vec<(usize, LinkMost)>,
    /// Steps in time.
    pub count: usize,
    /// What bolts, springs, connectors, struts, welds and glue carried, by
    /// the number of the joint, and what passed along them: each at the moment
    /// it carried most.
    pub joints: Vec<(usize, JointResult)>,
    pub fastened: Fastened,
    /// The pressure in each closed room.
    pub rooms: Vec<super::RoomPath>,
    /// Gaps that begin smaller than they are drawn, in words: to be told first.
    pub warnings: Vec<String>,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

/// Follows an impact on meshes that are there. `progress` is told at every
/// point of the history; `false` ends it and what was reached is given.
pub fn compute_impact_on(
    structure: &Structure,
    meshed: &[&Meshed],
    impact: &Impact,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<ImpactResult, AnalysisError> {
    check(structure)?;
    let mut made = problem::made(structure, meshed, impact)?;
    made.sample(impact);
    follow(structure, meshed, made, watch, progress).map(|r| r.0)
}

/// Lets a structure fall. The speeds and floors of `impact` are not read:
/// they come from `drop`.
pub fn compute_drop_on(
    structure: &Structure,
    meshed: &[&Meshed],
    drop: &Drop,
    impact: &Impact,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<(ImpactResult, DropReport), AnalysisError> {
    check(structure)?;
    if !structure.restraints.is_empty() {
        return Err(super::check::refuse(
            "a structure that falls cannot be held: take the restraints away".into(),
        ));
    }
    let mut made = problem::made(structure, meshed, impact)?;
    let falling = drop.study(made.study.bodies).map_err(in_words)?;
    made.study.bodies = falling.bodies;
    made.study.floors = falling.floors;
    made.study.gravity = falling.gravity;
    made.study.settings.end = falling.settings.end;
    made.sample(impact);
    follow(structure, meshed, made, watch, progress)
}

fn follow(
    structure: &Structure,
    meshed: &[&Meshed],
    made: problem::Made,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<(ImpactResult, DropReport), AnalysisError> {
    let stand = structure.bodies.iter().zip(meshed);
    let stand = stand.map(|(body, on)| Own {
        name: &body.name,
        solid: body.solid,
        mesh: Some(&*on.mesh),
    });
    let warnings = off_face::warnings(&stand.collect::<Vec<_>>(), &made.study.apart);
    start(watch, crate::Stage::Solve)?;
    let mut own = kangal_impact::Watch {
        progress,
        stopped: &watch.stopped,
    };
    let out = run(&made.study, &mut own).map_err(in_words)?;
    let report = DropReport::of(&out);
    let mut notes = made.notes;
    for (name, count) in made.bonds.iter().zip(&out.bonded) {
        if *count == 0 {
            notes.push(format!(
                "{name}: its faces are too far apart, nothing joins them"
            ));
        }
    }
    for (body, added) in structure.bodies.iter().zip(&out.added) {
        if *added > 0.0 {
            notes.push(format!(
                "{} got {:.2} % more mass in its small elements, for longer steps: it swings \
                 slower by about half of that, and where these elements are hit the force is \
                 too high",
                body.name,
                100.0 * added
            ));
        }
    }
    for &b in &made.study.rigid {
        notes.push(format!(
            "{} is counted as rigid: it has no stress, and what it pushes with against another \
             rigid body or the floor follows from the spring of the contact alone",
            structure.bodies[b].name
        ));
    }
    for (b, body) in made.study.bodies.iter().enumerate() {
        if !made.study.rigid.contains(&b) {
            let stiff = too_stiff(&body.mesh, &body.law).into_iter();
            notes.extend(stiff.map(|s| format!("{}: {s}", body.name)));
        }
    }
    if let Some(last) = out.history.last() {
        notes.extend(told_in_blow(&made.study.rooms, &out.rooms, &last.rooms));
    }
    let states: Vec<_> = out.history.iter().map(|h| &h.rooms[..]).collect();
    let named = made.study.rooms.iter().map(|r| (&*r.name, r.outside));
    let rooms = paths(named, &states);
    notes.extend(out.through.iter().map(|t| went_through(&made.study, t)));
    let (model, links) = (&made.model, &made.study.links);
    let told = carried::carried(structure, model, links, &made.fasteners, &out);
    notes.extend(told.notes);
    if out.short > 0 {
        notes.push(format!(
            "{} elements were taken out because they were folded so far that they held up the \
             steps, not because their material broke: where that is many, take smaller ones there",
            out.short
        ));
    }
    let mut result = outcome::results(meshed, out, notes);
    (result.joints, result.fastened) = (told.joints, told.fastened);
    (result.links, result.rooms) = (told.links, rooms);
    result.warnings = warnings;
    Ok((result, report))
}

/// Where a body went through itself or another one, and what helps.
fn went_through(study: &kangal_impact::Study, t: &Through) -> String {
    let [of, within] = t.bodies.map(|b| study.bodies[b].name.as_str());
    let [x, y, z] = t.at;
    let seen = format!(
        "at {:.3} ms; the place on the part as drawn is ({x:.1}, {y:.1}, {z:.1})",
        1e3 * t.time
    );
    if t.bodies[0] == t.bodies[1] {
        return format!(
            "{of} went through itself, first seen {seen}. {}",
            match study.itself {
                true =>
                    "Take smaller elements there: what goes deeper than half a facet or half \
                         a wall is let go",
                false => "Switch on that bodies touch themselves",
            }
        );
    }
    format!(
        "{of} went into {within}, first seen {seen}. Take smaller elements there; bodies that are \
         bonded to each other do not touch anywhere else"
    )
}

/// An error of the engine in the words of the user.
fn in_words(e: ImpactError) -> AnalysisError {
    match e {
        ImpactError::Body { error, .. } => crate::compute::solve_error(error),
        e => AnalysisError::Condition(e.to_string()),
    }
}
