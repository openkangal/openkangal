// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a nonlinear study is made of. Design: `docs/design/nonlinear.md`.

use super::rooms::Room;
use super::{Follow, Law, PutRight, There, TurningForce, Uneven};
use crate::coupling::Model;
use crate::Load;

/// Loads that rise and fall together.
#[derive(Clone, Debug, Default)]
pub struct LoadSet {
    /// For each body its loads. With large displacements a pressure stays
    /// square to the face as it moves and acts on its present area; forces
    /// and tractions keep their direction and their sum.
    pub bodies: Vec<Vec<Load>>,
    /// The force and the moment on each point of the model; may be empty.
    pub points: Vec<[f64; 6]>,
    /// For each body the strain it wants to take in every direction, as from
    /// warming; may be empty.
    pub free_strain: Vec<f64>,
    /// The same for bodies that are not equally warm: the strain at each node
    /// of the body, besides `free_strain`. May be empty, for all or for some.
    pub warmed: Vec<Vec<f64>>,
    /// Forces that turn along with the face they act on. With small
    /// displacements they keep their direction.
    pub turning: Vec<TurningForce>,
}

impl LoadSet {
    /// The loads given with the bodies and points of `model`.
    pub fn of_model(model: &Model) -> LoadSet {
        let point = |p: &crate::coupling::Point| {
            let (f, m) = (p.force, p.moment);
            [f[0], f[1], f[2], m[0], m[1], m[2]]
        };
        LoadSet {
            bodies: (model.bodies.iter())
                .map(|b| b.problem.loads.clone())
                .collect(),
            points: model.points.iter().map(point).collect(),
            free_strain: Vec::new(),
            warmed: Vec::new(),
            turning: Vec::new(),
        }
    }
}

/// A piece of the history. Between its start (where the last one ended; the
/// first starts without load) and its end every factor changes evenly.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub name: String,
    /// The factor of each load set at the end of the stage.
    pub loads: Vec<f64>,
    /// The factor of the displacements the supports ask for.
    pub moved: f64,
    /// How long the stage takes, for bodies that creep; 0: at once.
    pub hours: f64,
    /// Gives the bolts their preload. Before and after, and in every other
    /// stage, they pull as their length says.
    pub tighten: bool,
    /// What becomes of each bolt of the model by itself: the tension it is
    /// led to with its length free, N, or nothing: it keeps its length. Led
    /// to 0 it is loose. May be empty: `tighten` speaks for all.
    pub pulls: Vec<Option<f64>>,
    /// So much of the way to these tensions the stage goes: 1, or less when
    /// others go on with it.
    pub pulled: f64,
    /// The whole state is kept at its end ([`super::Outcome::paused`]), to go
    /// on from there another time.
    pub pause: bool,
    /// What is there during the stage: a number in [`Study::there`]. Where it is
    /// another one than in the stage before, things come or go.
    pub there: usize,
    /// How far such a change has come at the end of the stage: 1, or less when
    /// the next stages go on with it.
    pub comes: f64,
    /// The load is found, not given, so it can fall beyond its largest value.
    pub follow: Option<Follow>,
}

impl Stage {
    /// All `sets` load sets and the motions of the supports at `factor`.
    pub fn all(name: &str, sets: usize, factor: f64) -> Stage {
        Stage {
            name: name.into(),
            loads: vec![factor; sets],
            moved: factor,
            hours: 0.0,
            tighten: false,
            pulls: Vec::new(),
            pulled: 1.0,
            pause: false,
            there: 0,
            comes: 1.0,
            follow: None,
        }
    }

    /// The same stage with another factor for the motions of the supports.
    pub fn with_supports(mut self, factor: f64) -> Stage {
        self.moved = factor;
        self
    }

    /// The bolts are tightened while the factors go to `factor`.
    pub fn tighten(name: &str, sets: usize, factor: f64) -> Stage {
        Stage {
            tighten: true,
            ..Stage::all(name, sets, factor)
        }
    }

    /// The same stage with something of its own for each bolt.
    pub fn pulling(mut self, pulls: Vec<Option<f64>>) -> Stage {
        self.pulls = pulls;
        self
    }

    /// The tension each bolt of `model` is led to; `None`: all keep their
    /// length.
    pub(super) fn led(&self, model: &Model) -> Option<Vec<Option<f64>>> {
        let all: Vec<Option<f64>> = if !self.pulls.is_empty() {
            self.pulls.clone()
        } else if self.tighten {
            model.bolts.iter().map(|b| b.preload).collect()
        } else {
            Vec::new()
        };
        all.iter().any(Option::is_some).then_some(all)
    }

    /// The same stage over a time.
    pub fn lasting(mut self, hours: f64) -> Stage {
        self.hours = hours;
        self
    }

    /// The same stage beyond the largest load.
    pub fn following(mut self, how: Follow) -> Stage {
        self.follow = Some(how);
        self
    }
}

/// How the steps are chosen and when one is in balance. The defaults serve
/// ordinary parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    /// The first step, as a part of a stage.
    pub first: f64,
    /// No step is larger.
    pub largest: f64,
    /// No step is smaller: how closely a collapse load is found.
    pub smallest: f64,
    /// A step that needs more iterations is taken again in smaller ones.
    pub iterations: usize,
    /// The forces left over, as a part of the forces at work.
    pub force: f64,
    /// The last correction, as a part of the displacement of the step.
    pub motion: f64,
    /// The most plastic strain a point may gain in one step.
    pub strain: f64,
    /// How much the creep strain of a step may depend on whether the stress is
    /// that of its start or its end, as a part of the largest elastic strain.
    pub creep: f64,
}

impl Default for Control {
    fn default() -> Self {
        Control {
            first: 0.1,
            largest: 0.25,
            smallest: 1e-3,
            iterations: 16,
            force: 1e-4,
            motion: 1e-3,
            strain: 0.05,
            creep: 0.01,
        }
    }
}

/// Which steps keep their fields. The history has every step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keep {
    /// The end of each stage, and the last state before a limit.
    #[default]
    Ends,
    All,
}

/// A node of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeRef {
    pub body: usize,
    pub node: u32,
}

/// A nonlinear static study of the bodies, supports, beds, ties, points and
/// links, contacts, bolts, springs and joints of a model. The materials of the
/// model only say how stiff the springs of the contacts are, its loads are not
/// read: `loads` has them.
#[derive(Clone, Debug)]
pub struct Study<'a> {
    pub model: &'a Model,
    /// One per body.
    pub laws: Vec<Law>,
    /// The body is balanced in its deformed shape, however far it moves.
    pub large: bool,
    pub loads: Vec<LoadSet>,
    pub stages: Vec<Stage>,
    pub control: Control,
    pub keep: Keep,
    /// The nodes whose displacement the history tells.
    pub watched: Vec<NodeRef>,
    /// Weak damping: a drag against every motion that takes about this part
    /// of the strain energy ([`PART_OF_DRAG`]). It leads a part that snaps
    /// over to its next balance and has died away at the end of every stage.
    pub drag: Option<f64>,
    /// What faces are in each other without load presses little by little, over
    /// the first stage; else all of it from the first step on.
    pub eased: bool,
    /// What can be there in a stage; empty: the whole model in all of them.
    pub there: Vec<There>,
    /// Elements that get bad on the way are put right; `None`: the run ends
    /// there. Needs `large`.
    pub puts_right: Option<PutRight>,
    /// Closed rooms full of a gas or a liquid. They need `large`.
    pub rooms: Vec<Room>,
    /// How the elements of each body differ from its law; empty: not at all.
    pub uneven: Vec<Uneven>,
}

/// The usual part of the energy the drag takes.
pub const PART_OF_DRAG: f64 = 1e-4;

impl<'a> Study<'a> {
    /// The loads of `model` rise in one stage; small displacements.
    pub fn new(model: &'a Model, laws: Vec<Law>) -> Study<'a> {
        Study {
            model,
            laws,
            large: false,
            loads: vec![LoadSet::of_model(model)],
            stages: vec![Stage::all("Loading", 1, 1.0)],
            control: Control::default(),
            keep: Keep::default(),
            watched: Vec::new(),
            drag: None,
            eased: false,
            there: Vec::new(),
            puts_right: None,
            rooms: Vec::new(),
            uneven: Vec::new(),
        }
    }

    /// Another stage in which the only load set and the motions go to
    /// `factor`.
    pub fn then(mut self, name: &str, factor: f64) -> Study<'a> {
        self.stages.push(Stage::all(name, self.loads.len(), factor));
        self
    }
}

/// Where the computation stands, told before every iteration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// The number of the stage at work, and how far the last balanced step
    /// came in it (0 to 1).
    pub stage: usize,
    pub reached: f64,
    /// Where the step at work wants to get.
    pub aim: f64,
    /// The number of the step, from 1.
    pub step: usize,
    /// From 1.
    pub iteration: usize,
    /// The forces left over, as a part of those at work; `None` before the
    /// first iteration.
    pub left: Option<f64>,
}

impl Progress {
    /// How much of a study of `stages` stages is done, 0 to 1. Every stage
    /// counts alike, so it says how far the loads have come and not how much
    /// time is left. In a motion the time is one more stage.
    pub fn done(&self, stages: usize) -> f64 {
        ((self.stage as f64 + self.reached) / stages.max(1) as f64).clamp(0.0, 1.0)
    }
}

/// Who follows the computation and may end it.
pub struct Watch<'a> {
    /// `false` ends the computation; the steps done are kept.
    pub progress: &'a mut dyn FnMut(&Progress) -> bool,
    /// Asked often; `true` ends the computation in the same way.
    pub stopped: &'a dyn Fn() -> bool,
    /// The largest factor, in bytes; a larger one is refused.
    pub memory: usize,
}
