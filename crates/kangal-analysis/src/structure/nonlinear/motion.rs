// SPDX-License-Identifier: AGPL-3.0-or-later
//! A motion over time that begins at rest under loads: the static stages of
//! the nonlinear case, then the time (docs/design/nonlinear.md, "Motion").
//! For events of some milliseconds and longer; shorter ones and blows are
//! [`crate::structure::impact`].

pub use kangal_fe::nonlinear::motion::{MotionPoint, Table, Work};

use super::super::check::{check, check_loads, density, refuse};
use super::super::masses::refuse_any;
use super::super::{FaceJoint, JointKind};
use super::{
    check_nonlinear, check_rooms, check_start_shape, in_words, outcome, problem, Load, Nonlinear,
    NonlinearResult, Progress, Structure,
};
use crate::compute::{start, vectors};
use crate::frequency::TONNE_PER_MM3;
use crate::{AnalysisError, Meshed, Watch};
use glam::DVec3;
use kangal_fe::nonlinear::motion::{run, Motion};
pub use kangal_fe::nonlinear::Balance;
use kangal_fe::nonlinear::Watch as Follow;

/// What happens after the static start.
#[derive(Clone, Debug)]
pub struct Course {
    /// Whether the stages of [`Nonlinear`] come first. Without them nothing
    /// is loaded at the start, and the bodies may be free.
    pub loaded_start: bool,
    /// When it ends, s.
    pub end: f64,
    /// The factor of each load over the time, in their order: points
    /// `[time, factor]`. Empty or missing: as the static start left it.
    pub loads: Vec<Table>,
    /// The factor of the displacements the restraints ask for.
    pub moved: Table,
    /// The speed of each body at the start, mm/s; may be empty.
    pub velocities: Vec<DVec3>,
    /// Against the speed, times the mass, 1/s.
    pub damping: f64,
    /// The longest step, s; `None`: a twentieth of the time.
    pub longest: Option<f64>,
    /// The error of one step, as a part of how far things have moved.
    pub error: f64,
    /// 0 to 1/3: how much the shortest vibrations are calmed.
    pub calming: f64,
    /// Kept states, about evenly over the time.
    pub frames: usize,
}

impl Course {
    pub fn until(end: f64) -> Course {
        Course {
            loaded_start: true,
            end,
            loads: Vec::new(),
            moved: Vec::new(),
            velocities: Vec::new(),
            damping: 0.0,
            longest: None,
            error: 1e-3,
            calming: 0.05,
            frames: 20,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MotionResult {
    /// All steps, those of the static start first, as a nonlinear case gives
    /// them.
    pub result: NonlinearResult,
    /// The steps in time, the first at 0.
    pub points: Vec<MotionPoint>,
    /// For each kept step its time (`None`: in the static start) and the
    /// speed of the nodes, mm/s.
    pub moving: Vec<(Option<f64>, Vec<DVec3>)>,
    /// The energy that the method took or made up; its text has it in J and
    /// in per cent.
    pub balance: Balance,
}

impl MotionResult {
    /// What the energy says about the steps, in words; `None`: nothing.
    pub fn doubt(&self) -> Option<String> {
        (self.balance.share() > 0.01).then(|| format!("{}: take shorter steps", self.balance))
    }
}

/// Names the joint that a static case knows and a motion does not.
fn check_moving_joints(structure: &Structure) -> Result<(), AnalysisError> {
    for joint in &structure.joints {
        let what = match &joint.kind {
            JointKind::Faces {
                behaviour: FaceJoint::Bonded | FaceJoint::Sliding,
                ..
            } => continue,
            JointKind::Faces { .. } => "faces that can part yet; for blows take an impact",
            JointKind::Bolt(_) => "bolts yet",
            JointKind::Weld(_) => "welds yet",
            JointKind::Connector(_) => "connectors yet",
            JointKind::Strut(_) | JointKind::Spring(_) => "springs between points yet",
        };
        return Err(refuse(format!(
            "{}: a motion over time does not know {what}",
            joint.name
        )));
    }
    Ok(())
}

/// Follows a motion on meshes that are there. `progress` as for a nonlinear
/// case; the time is the stage after the last.
pub fn compute_motion_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    how: &Nonlinear,
    course: &Course,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<MotionResult, AnalysisError> {
    if course.loaded_start {
        check_nonlinear(structure, loads, how)?;
    } else {
        check(structure)?;
        check_loads(structure, loads)?;
        check_rooms(loads, how)?;
        if how.behaviours.len() != structure.bodies.len() {
            return Err(AnalysisError::BadInput("not every body has its behaviour"));
        }
    }
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    check_moving_joints(structure)?;
    refuse_any(structure, "a motion over time")?;
    check_start_shape(meshed, how)?;
    let densities = (structure.bodies.iter())
        .map(|b| density(b, "its motion").map(|d| d * TONNE_PER_MM3))
        .collect::<Result<_, _>>()?;
    start(watch, crate::Stage::Solve)?;
    let made = problem::Problem::new(structure, meshed, loads, how, problem::Begins::Moving)?;
    let mut study = made.study(how);
    if !course.loaded_start {
        study.stages.clear();
    }
    let motion = Motion {
        loads: course.loads.clone(),
        moved: course.moved.clone(),
        velocities: course.velocities.iter().map(|v| v.to_array()).collect(),
        damping: course.damping,
        longest: course.longest,
        error: course.error,
        calming: course.calming,
        frames: course.frames,
        ..Motion::until(course.end, densities)
    };
    let mut follow = Follow {
        progress,
        stopped: &watch.stopped,
        memory: kangal_limits::memory(),
    };
    let out = run(&study, &motion, &mut follow).map_err(in_words)?;
    let balance = out.balance();
    let time = |history: usize| {
        let own = out.points.iter().find(|p| p.history == history);
        own.map(|p| p.time)
    };
    let moving = (out.outcome.kept.iter().zip(&out.velocities))
        .map(|(k, v)| (time(k.history), v.iter().flat_map(|v| vectors(v)).collect()))
        .collect();
    Ok(MotionResult {
        moving,
        balance,
        result: outcome::results(structure, meshed, &made, out.outcome)?,
        points: out.points,
    })
}
