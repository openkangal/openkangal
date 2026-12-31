// SPDX-License-Identifier: AGPL-3.0-or-later
//! A static case whose answer depends on the way there: plastic metals, large
//! displacements, rubber (docs/design/nonlinear.md). Bodies, joints,
//! restraints and loads are those of the linear case; [`Nonlinear`] adds how
//! the bodies answer and in which stages the loads act. A single part is a
//! [`Structure`] of one body.
//!
//! `problem.rs` hands it to the element layer, `outcome.rs` puts the results
//! of the bodies one after the other. `unloaded.rs` goes the way back, to the
//! shape before the load.

mod between;
pub mod motion;
mod outcome;
mod own_state;
mod present;
mod problem;
mod unloaded;

pub use between::Between;
pub use kangal_fe::coupling::{BoltForces, Bonding, Standing, Wear};
pub use kangal_fe::nonlinear::{
    hand, is_too_stiff, point, times_in_bending, Beyond, Cause, ContactState, Control, Cords,
    Creep, Doubt, Ending, Entered, Faster, Follow, Hardening, HistoryPoint, Keep, Limit, Paused,
    Peak, Progress, PutRight, Quality, Reached, Relaxation, Righted, Rubber, Softening, Spread,
    Stage, TooStiff, Trust, Verdict, Worn, MOST_BRANCHES, PART_OF_DRAG,
};

pub use own_state::OwnState;
pub use present::Present;
pub use problem::own_law;
pub(super) use problem::{law, nearest};
pub use unloaded::{compute_free_shape_on, Drawn, FreeShape};

use super::check::{check, check_loads};
use super::loose::freedom;
use super::one_body::{is_one, restraints};
use super::{mesh_structure, BodyRange, Fastened, JointResult, Load, Structure};
use crate::compute::{check_restraints, start};
use crate::{AnalysisError, Meshed, StaticResult, Watch};
use glam::DVec3;
use kangal_fe::nonlinear::{run_on, NonlinearError, Watch as Watching};
use kangal_linsolve::SolveError;
use std::sync::Arc;

/// How a body answers to strain. Young's modulus and Poisson's ratio are those
/// of its [`crate::Material`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Behaviour {
    #[default]
    Elastic,
    /// Yields along a curve of true stress over plastic strain, MPa.
    Plastic(Hardening),
    /// Creeps in the stages that last, and yields as well when there is a
    /// curve.
    Creeping {
        creep: Creep,
        hardening: Option<Hardening>,
    },
    /// The energy of rubber and its bulk modulus, MPa. Reads nothing of the
    /// material. Needs `large`.
    Rubber { energy: Rubber, bulk: f64 },
    /// Elastic or rubber at once, and the stress falls in the stages that
    /// last.
    Relaxing {
        at_once: Box<Behaviour>,
        relaxation: Relaxation,
    },
    /// A law that comes from elsewhere ([`point`]). Reads nothing of the
    /// material.
    Own(point::OwnLaw),
}

/// What a nonlinear case has beside the linear one.
#[derive(Clone, Debug, Default)]
pub struct Nonlinear {
    /// One per body.
    pub behaviours: Vec<Behaviour>,
    /// Balance on the deformed shape, however far it moves. A pressure then
    /// stays square to its faces.
    pub large: bool,
    /// The factors of the loads, in their order, at the end of each stage; a
    /// stage's `moved` is the factor of the displacements the restraints ask
    /// for, its `pulls` the bolts in the order of their joints. None: one
    /// stage to the full loads.
    pub stages: Vec<Stage>,
    pub control: Control,
    pub keep: Keep,
    /// Body and place of the points the history follows (their nearest
    /// nodes).
    pub watched: Vec<(usize, DVec3)>,
    /// How far each node of all bodies is off its place before any load, in
    /// the order of the results: a buckling shape times a small amount
    /// ([`crooked`]), or empty. A perfectly straight part would not buckle.
    /// Displacements count from there.
    pub start_shape: Vec<DVec3>,
    /// Weak damping, which leads a part that snaps over to its next balance:
    /// the part of the energy it may take, usually [`PART_OF_DRAG`].
    pub drag: Option<f64>,
    /// Goes on from this state. The stages that led to it stand in `stages` as
    /// well; the history begins with it.
    pub from: Option<Arc<Paused>>,
    /// What can be there in a stage ([`Stage::there`]); none: everything in all
    /// of them.
    pub present: Vec<Present>,
    /// Every body touches itself where it folds, with this friction. Needs
    /// `large`.
    pub itself: Option<f64>,
    /// What faces are in each other without load presses little by little, over
    /// the first stage.
    pub eased: bool,
    /// What faces that can part lose by rubbing, and pressures that enter there.
    pub between: Vec<Between>,
    /// When elements that get bad on the way are put right; needs `large`.
    pub puts_right: Option<PutRight>,
    /// How each body differs from its behaviour; empty: none does.
    pub own: Vec<Option<OwnState>>,
}

/// A buckling shape as the start of a nonlinear case, its largest amount `by`.
pub fn crooked(shape: &super::BucklingShape, by: f64) -> Vec<DVec3> {
    let longest = (shape.shape.iter()).fold(0.0f64, |m, d| m.max(d.length()));
    let scale = if longest > 0.0 { by / longest } else { 0.0 };
    shape.shape.iter().map(|d| scale * *d).collect()
}

/// A step with its fields.
#[derive(Clone, Debug)]
pub struct NonlinearStep {
    /// Its number in the history.
    pub history: usize,
    /// All bodies together, as from the linear case: displacement and true
    /// stress. The energy is the elastic one; the error is how far the stress
    /// of the elements is from the smooth one, percent.
    pub field: StaticResult,
    /// The equivalent plastic strain at each node.
    pub plastic_strain: Vec<f64>,
    /// The equivalent creep strain at each node.
    pub creep_strain: Vec<f64>,
    /// The faces that can part.
    pub contacts: Vec<ContactState>,
    /// By body: where it touches itself, when that was asked for.
    pub own: Vec<ContactState>,
    /// The bolts by the number of their joint: tension, shear, torque and
    /// bending.
    pub bolts: Vec<(usize, BoltForces)>,
    /// What welds, connectors, struts and glue carry, and the resultant of
    /// each by the number of its joint. With large displacements the axes of
    /// welds and connectors are those as drawn: they turn with the first side.
    pub fastened: Fastened,
    pub joints: Vec<(usize, JointResult)>,
    /// For each element, body after body, whether it has yielded.
    pub yielded: Vec<bool>,
    /// How far this step can be trusted, with reasons in words.
    pub verdict: Verdict,
}

#[derive(Clone, Debug)]
pub struct NonlinearResult {
    /// Every balanced step, the first one without load: the
    /// load-displacement curve of the watched points.
    pub history: Vec<HistoryPoint>,
    /// The end of each stage, or every step ([`Keep`]).
    pub steps: Vec<NonlinearStep>,
    /// Whether every stage was carried through; a [`Limit`] says in words why
    /// not. What was reached is in the results all the same.
    pub ending: Ending,
    pub bodies: Vec<BodyRange>,
    /// The whole state at the end of the last stage done that asks for it
    /// ([`Stage::pause`]).
    pub paused: Option<Paused>,
    /// The pressure in each closed room.
    pub rooms: Vec<super::RoomPath>,
    /// What the user should know, in words: bodies whose elements are too stiff.
    pub notes: Vec<String>,
}

fn check_rooms(loads: &[Load], how: &Nonlinear) -> Result<(), AnalysisError> {
    for load in loads {
        if let Load::Room(room) = load {
            room.check_at_rest(how.large)?;
        }
    }
    Ok(())
}

/// Refuses what cannot be computed before the time for the meshes is spent.
pub fn check_nonlinear(
    structure: &Structure,
    loads: &[Load],
    how: &Nonlinear,
) -> Result<(), AnalysisError> {
    check(structure)?;
    check_loads(structure, loads)?;
    super::by_place::refuse_any(structure, "a nonlinear case")?;
    check_rooms(loads, how)?;
    if how.behaviours.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its behaviour"));
    }
    if how.stages.iter().any(|s| s.loads.len() != loads.len()) {
        return Err(AnalysisError::BadInput("the factors of a stage"));
    }
    present::check(structure, how)?;
    between::check(structure, loads, how)?;
    own_state::check(structure, how)?;
    if how.itself.is_some_and(|f| !(f >= 0.0 && f.is_finite())) {
        return Err(AnalysisError::BadInput(
            "the friction of a body with itself",
        ));
    }
    if how.watched.iter().any(|w| w.0 >= structure.bodies.len()) {
        return Err(AnalysisError::BadInput("a point to follow"));
    }
    if is_one(structure) {
        check_restraints(structure.bodies[0].solid, &restraints(structure))
    } else {
        // Refuses what nothing holds.
        freedom(structure).map(|_| ())
    }
}

/// Meshes and computes. `progress` is told every iteration; `false` ends the
/// computation and what was reached is given.
pub fn compute_nonlinear(
    structure: &Structure,
    loads: &[Load],
    how: &Nonlinear,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<NonlinearResult, AnalysisError> {
    check_nonlinear(structure, loads, how)?;
    let meshed = mesh_structure(structure, watch)?;
    let meshed: Vec<&Meshed> = meshed.iter().collect();
    compute_nonlinear_on(structure, &meshed, loads, how, watch, progress)
}

/// [`compute_nonlinear`] on the meshes of [`mesh_structure`], in the order of
/// the bodies.
pub fn compute_nonlinear_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    how: &Nonlinear,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<NonlinearResult, AnalysisError> {
    check_nonlinear(structure, loads, how)?;
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    check_start_shape(meshed, how)?;
    start(watch, crate::Stage::Solve)?;
    let made = problem::Problem::new(structure, meshed, loads, how, problem::Begins::Held)?;
    let study = made.study(how);
    let outcome = run_on(
        &study,
        how.from.as_deref(),
        &mut Watching {
            progress,
            stopped: &watch.stopped,
            memory: kangal_limits::memory(),
        },
    )
    .map_err(in_words)?;
    outcome::results(structure, meshed, &made, outcome)
}

fn check_start_shape(meshed: &[&Meshed], how: &Nonlinear) -> Result<(), AnalysisError> {
    let nodes: usize = meshed.iter().map(|m| m.mesh.nodes.len()).sum();
    if how.start_shape.is_empty() || how.start_shape.len() == nodes {
        Ok(())
    } else {
        Err(AnalysisError::BadInput(
            "the start shape is of another mesh",
        ))
    }
}

/// An error of the engine in the words of the user.
fn in_words(e: NonlinearError) -> AnalysisError {
    match e {
        NonlinearError::Model(e) => super::joints::coupling_error("the joints", e),
        NonlinearError::Body { error, .. } => crate::compute::solve_error(error),
        NonlinearError::Solve(SolveError::Stopped) => AnalysisError::Stopped,
        NonlinearError::Solve(SolveError::TooLarge(_)) => AnalysisError::TooLarge(
            "a nonlinear case needs its equations factorised, and these are too many; use larger \
             elements"
                .into(),
        ),
        e => AnalysisError::Condition(e.to_string()),
    }
}
