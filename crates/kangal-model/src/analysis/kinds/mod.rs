// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kinds of study (docs/design/study-kinds.md). What the document, its
//! states, the tree and the dialogs have to know of a kind stands in one
//! [`Kind`], each in a file of its own; how a kind is computed stands in
//! `kangal-cmd-analysis/src/engines/`. A new kind is a variant here, its file,
//! its engine and its texts: nothing else asks which kind a study is.

mod as_made;
mod buckling;
mod combined;
mod fatigue;
mod flow;
mod flow_air;
mod flow_carried;
mod flow_cells;
mod flow_choices;
mod flow_eddies;
mod flow_fire;
mod flow_gas;
mod flow_ice;
mod flow_kinds;
mod flow_medium;
mod flow_onset;
mod flow_shear;
mod flow_shine;
mod flow_sprays;
mod flow_steps;
mod frequency;
mod giving;
mod heat;
mod impact;
mod judging;
mod nonlinear;
mod notch;
mod piece;
mod response;
mod rotor;
mod shields;
mod static_case;
mod thrown;

pub use as_made::{AsMade, Finish, Reached};
pub use fatigue::{Repeating, Repeats, CONSTANT, FOURTH, LIFE_TURN, SECOND, THIRD};
pub use flow::Flowing;
pub use flow_air::{CarriedGas, FlowDraught, FlowGases, FlowPeople};
pub use flow_carried::{FlowGrains, FlowOverTime, GrainAtWall, GrainSpread};
pub use flow_cells::{FlowBending, FlowClosing, FlowRefine, FlowSection};
pub use flow_choices::{FlowBegins, FlowCells, FlowEnds, FlowHeat, FlowLayers, Swirls};
pub use flow_eddies::{FlowEddies, FlowFollowed, FlowModel, FlowTuning};
pub use flow_fire::{BurnsBy, FlowFire, FlowFuel};
pub use flow_gas::{Critical, FlowGas, GasLaw};
pub use flow_ice::{FlowIce, ICE_FROZEN, ICE_SHARE, ICE_THICK, ICE_WALL, ICE_WATER};
pub use flow_kinds::{StandsOn, StreamAround, ThroughFlow};
pub use flow_medium::{Medium, OwnFluid};
pub use flow_onset::{FlowOnset, FlowStir};
pub use flow_shear::{FlowShear, ShearLaw};
pub use flow_shine::{FlowShine, FlowSun, SunBy, SunHere};
pub use flow_sprays::{
    DropLiquid, GrainActs, GrainDrops, GrainWear, OwnLiquid, DROP_FILM, GRAIN_WORN,
};
pub use flow_steps::{FlowListener, FlowPace, FlowSlice};
pub(super) use heat::gives_temperature;
pub(super) use heat::FILM_FEED;
pub use impact::{Blow, Fall, FrictionOfSliding, Hit, Toward};
pub use judging::{BelowCurve, CountedStress, Judging, MeanRule, Reserve, StrainMeanRule};
pub use nonlinear::{Bent, DrawnLoaded, Falling, Loading, Reach, Way, FREE_SHAPE};
pub use notch::{EventsMeet, NotchRule};
pub use piece::Piece;
pub use response::{
    Following, Looked, Running, ShakenBy, Shaking, Stiff, SupportsGo, Sweep, Together, TwoDampings,
};
pub use rotor::{Speeds, StiffnessRange};
pub use shields::Shields;
pub use thrown::Thrown;

use super::forms::{FieldForm, Filled, Form, Moves, StudyForm};
use super::gives::Gives;
use super::graph::Feed;
use super::{Load, Restraint, SensorKind, Shown, Values};
use crate::material::Material;
use kangal_matdata::{Needs, StudyKind as Needing, TemperatureRange};
use serde::{Deserialize, Serialize};

/// The values by place of these kinds that are written by name.
pub(super) static FIELDS: &[&FieldForm] = &[
    &LIFE_TURN,
    &FREE_SHAPE,
    &GRAIN_WORN,
    &DROP_FILM,
    &ICE_THICK,
    &ICE_SHARE,
    &ICE_FROZEN,
    &ICE_WATER,
    &ICE_WALL,
];

/// What a study computes, with the settings only this kind has.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StudyKind {
    /// Displacements and stresses under loads that stand still.
    Static,
    /// The lowest natural frequencies.
    Frequency { modes: usize },
    /// Displacements and stresses on the way of loads under which it yields,
    /// bends far or is of rubber.
    Nonlinear(Loading),
    /// A fall onto a hard floor.
    Drop(Fall),
    /// Bodies that fly against a wall or against each other.
    Impact(Hit),
    /// The solutions of static cases, each so many times, added up.
    Combined,
    /// How many times the loads of a static case can grow until the part
    /// gives way: the first factors, with `turned` also of the loads turned
    /// round.
    Buckling {
        factors: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        turned: bool,
    },
    /// The temperatures when they no longer change.
    HeatSteady,
    /// The temperatures while they change.
    HeatOverTime(OverTime),
    /// A gas or liquid in the hollow of the bodies.
    FlowThrough(ThroughFlow),
    /// A stream of it around them.
    FlowAround(StreamAround),
    /// How often the loads of a case can come and go.
    Fatigue(Repeating),
    /// The whirling of a turning shaft on bearings.
    Rotor(Speeds),
    /// Everything swings steadily, at one frequency after the other.
    Harmonic(Sweep),
    /// A rough ride: how much shaking there is at each frequency.
    Random(Shaking),
    /// A shock, given by what it does to a mass on a spring.
    Shock(Shaking),
    /// The base or the loads follow a table over time.
    MotionOverTime(Following),
    /// A kind that is only described (`forms/`).
    Form(Filled<StudyForm>),
}

/// How long a study over time runs and how it is followed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverTime {
    /// s.
    pub end: f64,
    /// The temperature the part starts at when nothing else is said, °C.
    pub start: f64,
    /// The error a step may make, K: it decides how long the steps are.
    pub accuracy: f64,
    /// So many moments are kept, evenly spread.
    pub kept: u32,
    /// It ends when no temperature would change by more than this any more, K.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settles: Option<f64>,
    /// It ends when the warmest place gets here, from below or above, °C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<f64>,
}

/// What a study in which metals yield has beside that; it is known from its
/// solution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Beside {
    pub creep: bool,
    /// Faces pressed on each other.
    pub contact: bool,
    /// Faces that wear.
    pub wear: bool,
    /// The shape before the load was looked for.
    pub free: bool,
}

impl Beside {
    pub const NOTHING: Beside = Beside {
        creep: false,
        contact: false,
        wear: false,
        free: false,
    };
}

/// What pictures and tables of a kind show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shows {
    /// Displacements and stresses under loads.
    #[default]
    Stress,
    /// Displacements, stresses and what has yielded, state after state or
    /// moment after moment.
    Yielding(Beside),
    /// The largest displacement and stress of every place, at no one moment.
    Largest,
    /// Shapes without a size of their own.
    Shapes,
    /// Temperatures and the heat that flows.
    Heat,
    /// The same, with the current that makes the heat: of a solution, never
    /// of a kind.
    HeatOfCurrent,
    /// Speeds and pressures of a fluid, on the walls and in the room.
    Flow,
    /// Lives, and how far the loads are from the wanted one.
    Life,
    /// The same, with the turning of the directions of the stress: of a
    /// solution, never of a kind.
    LifeTurning,
    /// What the form of this name says.
    Form(&'static str),
}

impl Shows {
    /// Are its displacements the true way of the part, never amplified?
    pub fn is_true_size(self) -> bool {
        // Parts that move in a flow.
        self == Shows::Flow || self.form().is_some_and(|f| f.moves == Moves::TrueSize)
    }

    /// Do its fields say where the part moves to?
    pub fn moves(self) -> bool {
        match self {
            Shows::Stress | Shows::Yielding(_) | Shows::Largest | Shows::Shapes => true,
            Shows::Heat | Shows::HeatOfCurrent | Shows::Flow => false,
            Shows::Life | Shows::LifeTurning => false,
            Shows::Form(_) => self.fields().contains(&Shown::Displacement),
        }
    }

    /// Of a described kind the values its pictures can show, the usual one
    /// first; empty for one with code of its own.
    pub fn fields(self) -> &'static [Shown] {
        self.form().map_or(&[], |f| f.kind.gives.fields)
    }

    /// Has it a room of a fluid, that can be cut and followed by lines?
    pub fn has_room(self) -> bool {
        self == Shows::Flow || self.fields().contains(&Shown::Speed)
    }

    /// The form of a described kind.
    pub fn form(self) -> Option<&'static StudyForm> {
        match self {
            Shows::Form(id) => StudyForm::find(id),
            _ => None,
        }
    }

    /// Does the stress of a step add up to forces? The largest values of
    /// each place, and shapes without a size, do not.
    pub fn has_forces(self) -> bool {
        let parts = |s: &Shown| matches!(s, Shown::Stress(_));
        match self {
            Shows::Stress | Shows::Yielding(_) => true,
            _ => !self.swings() && self.fields().iter().any(parts),
        }
    }

    /// Are its steps shapes that swing to both sides?
    pub fn swings(self) -> bool {
        match self.form() {
            Some(f) => f.moves == Moves::Swinging,
            None => self == Shows::Shapes,
        }
    }
}

/// What a kind of study is about, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Structure,
    Vibration,
    Heat,
    Flow,
    /// Electric and magnetic fields.
    Electric,
    Sound,
    /// Lenses, mirrors and lamps.
    Light,
    /// Mechanisms.
    Motion,
    Shape,
    Life,
}

impl Family {
    /// The text key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Family::Structure => "map_structure",
            Family::Vibration => "map_vibration",
            Family::Heat => "map_heat",
            Family::Flow => "map_flow",
            Family::Electric => "map_electric",
            Family::Sound => "map_sound",
            Family::Light => "map_light",
            Family::Motion => "map_motion",
            Family::Shape => "map_shape",
            Family::Life => "map_life",
        }
    }
}

/// Has something to hold the part?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// It cannot be computed without.
    Must,
    /// Without, the part floats, which is said.
    CanFloat,
    /// It takes no restraints: they are those of its inputs.
    ByInputs,
    /// Nothing moves in it: it takes no restraints.
    Not,
}

/// What a study is computed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// The volume mesh of its bodies.
    Mesh,
    /// A mesh or grid it makes itself of the bodies: middles of thin walls,
    /// bars, the room of a fluid.
    Own,
    /// What is typed alone: the shape of the document does not count, but its
    /// features may be asked for their numbers.
    Numbers,
    /// The solutions of other studies only.
    Solutions,
}

/// What the program knows of a kind of study.
pub struct Kind {
    /// The base name of a study of this kind.
    pub base: &'static str,
    pub family: Family,
    /// The text key of the question it answers.
    pub question: &'static str,
    /// The command that makes it, which is also its icon.
    pub command: &'static str,
    /// The prompt of that command.
    pub prompt: &'static str,
    /// The text key of its solution in the tree.
    pub solution: &'static str,
    pub basis: Basis,
    pub held: Held,
    pub restraints: fn(&Restraint) -> bool,
    /// The loads it takes; `None`: it has no loads at all.
    pub loads: Option<fn(&Load) -> bool>,
    /// One of its loads must be such a one, else it cannot be computed, and
    /// the text key that says so.
    pub needs_load: Option<(fn(&Load) -> bool, &'static str)>,
    /// Does a material have the values it is computed with?
    pub has_values: fn(&Material) -> bool,
    /// The values it reads, when the plain elastic ones are not all: they
    /// count in its stamp.
    pub needing: fn(StudyKind) -> Option<Needs>,
    /// What it can take from other studies.
    pub feeds: &'static [Feed],
    /// The numbers and fields that come out of it.
    pub gives: &'static Gives,
    pub shows: Shows,
    /// Does its result have moments to choose from?
    pub over_time: bool,
    /// Do faces that only touch part and slide in it? Else they stay
    /// together.
    pub joints_open: bool,
    /// Can its mesh be refined until the error is small, or of a field until
    /// its numbers stand still?
    pub refines: bool,
    /// What can be watched in it.
    pub sensors: &'static [SensorKind],
    /// So many of them, the first ones, are there from the start.
    pub first_sensors: usize,
    /// Are these values of a study of this kind?
    pub is_value: fn(&Values) -> bool,
    /// Are its own settings within their limits?
    pub is_usable: fn(StudyKind) -> bool,
    /// Its settings as a stamp writes them.
    pub settings: fn(StudyKind) -> String,
    /// Does the density count whatever loads it?
    pub reads_density: bool,
}

/// The material values the first kinds ask for.
fn is_elastic(m: &Material) -> bool {
    m.young_modulus > 0.0 && m.density > 0.0
}

/// Does `m` have everything a study `needing` it cannot do without, at room
/// temperature?
pub(super) fn has_all(needing: Needing, m: &Material) -> bool {
    let needs = Needs::of(needing);
    m.full_data()
        .check_for(&needs, TemperatureRange::default())
        .is_ready()
}

impl StudyKind {
    /// The kinds with code of their own as a new study starts, in the order of
    /// their commands. Ask [`StudyKind::all_new`] for all.
    pub const NEW: &'static [StudyKind] = &[
        StudyKind::Static,
        StudyKind::Nonlinear(Loading::USUAL),
        StudyKind::Drop(Fall::USUAL),
        StudyKind::Impact(Hit::USUAL),
        StudyKind::Frequency {
            modes: StudyKind::MODES,
        },
        StudyKind::Combined,
        StudyKind::Buckling {
            factors: StudyKind::FACTORS,
            turned: false,
        },
        StudyKind::HeatSteady,
        StudyKind::HeatOverTime(OverTime::USUAL),
        StudyKind::FlowThrough(ThroughFlow::USUAL),
        StudyKind::FlowAround(StreamAround::USUAL),
        StudyKind::Harmonic(Sweep::USUAL),
        StudyKind::Random(Shaking::USUAL),
        StudyKind::Shock(Shaking::USUAL),
        StudyKind::MotionOverTime(Following::USUAL),
        StudyKind::Rotor(Speeds::USUAL),
        StudyKind::Fatigue(Repeating::USUAL),
    ];

    /// What there is to know of this kind.
    pub fn about(self) -> &'static Kind {
        match self {
            StudyKind::Static => &static_case::KIND,
            StudyKind::Nonlinear(_) => &nonlinear::KIND,
            StudyKind::Drop(_) => &impact::DROP,
            StudyKind::Impact(_) => &impact::IMPACT,
            StudyKind::Frequency { .. } => &frequency::KIND,
            StudyKind::Combined => &combined::KIND,
            StudyKind::HeatSteady => &heat::STEADY,
            StudyKind::HeatOverTime(_) => &heat::OVER_TIME,
            StudyKind::FlowThrough(_) => &flow_kinds::THROUGH,
            StudyKind::FlowAround(_) => &flow_kinds::AROUND,
            StudyKind::Buckling { .. } => &buckling::KIND,
            StudyKind::Rotor(_) => &rotor::KIND,
            StudyKind::Harmonic(_) => &response::HARMONIC,
            StudyKind::Random(_) => &response::RANDOM,
            StudyKind::Shock(_) => &response::SHOCK,
            StudyKind::MotionOverTime(_) => &response::MOTION,
            StudyKind::Fatigue(_) => &fatigue::KIND,
            StudyKind::Form(f) => &f.of.kind,
        }
    }

    /// The base name of a study of this kind.
    #[doc(hidden)]
    pub fn base(self) -> &'static str {
        self.about().base
    }

    /// The command that makes it, which is also its icon.
    #[doc(hidden)]
    pub fn command(self) -> &'static str {
        self.about().command
    }

    /// What can be watched in it, the first ones from the start.
    pub fn sensors(self) -> &'static [SensorKind] {
        self.about().sensors
    }

    /// The sensors a new study starts with.
    pub(super) fn first_sensors(self) -> &'static [SensorKind] {
        &self.sensors()[..self.about().first_sensors]
    }
}
