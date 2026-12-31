// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which engine works out how a result changes with the shape, for each kind
//! of study (docs/design/adjoint.md). A further one is a line in [`ENGINES`]:
//! with it the dialog offers its results.

use super::{frequency_adjoint, heat_adjoint, static_adjoint, BodyOf, Job};
use crate::analysis::{StudyKind, LOADED, TEMPERATURE};
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::{AnalysisError, Watch};
use kangal_field::Sensitivity;

/// The result that is looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sought {
    /// The largest von Mises stress, MPa.
    Stress,
    /// The same within `radius` mm of a place; none: of where it is now.
    StressNear { at: Option<DVec3>, radius: f64 },
    /// How far a place moves, mm; none: the one that moves most.
    Displacement(Option<DVec3>),
    /// The work of the forces, N mm.
    Compliance,
    /// The force of the support nearest to a place on the part along this unit
    /// way, N; without a place of the first one.
    Reaction { at: Option<DVec3>, way: DVec3 },
    /// How many times the loads can grow until it buckles, by the number of
    /// the way it does, from 1.
    LoadFactor(usize),
    /// Of the bodies, g.
    Mass,
    /// °C, wherever it is.
    HighestTemperature,
    /// Of a place, °C; none: the hottest one.
    Temperature(Option<DVec3>),
    /// Over the volume of the part, °C.
    MeanTemperature,
    /// Of the mode with this number, from 1, Hz.
    Frequency(usize),
    /// From the inlets to the open ends, Pa.
    PressureLoss,
    /// How far the speed at the open ends is off its mean, as a part of it.
    Unevenness,
    /// Of a fluid on the walls along this unit way, N.
    WallForce(DVec3),
    /// Of what leaves at the open ends: its turning against its going on.
    Swirl,
    /// Of a fluid on the walls about the line through a place, mm, along a unit way, N m.
    WallMoment { at: DVec3, way: DVec3 },
    /// Of what leaves at the open ends of a flow, °C.
    OutflowTemperature,
    /// How far that temperature is off its mean, K.
    UnevenTemperature,
    /// Of the walls of a flow, °C.
    HottestWall,
    /// What the walls give a fluid, W.
    WallHeat,
}

impl Sought {
    /// Its name in the setting `result`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Sought::Stress => "stress",
            Sought::StressNear { .. } => "stress_near",
            Sought::Reaction { .. } => "reaction",
            Sought::LoadFactor(_) => "load_factor",
            Sought::MeanTemperature => "mean_temperature",
            Sought::Unevenness => "unevenness",
            Sought::Displacement(_) => "displacement",
            Sought::Compliance => "compliance",
            Sought::Mass => "mass",
            Sought::HighestTemperature => "highest_temperature",
            Sought::Temperature(_) => "temperature",
            Sought::Frequency(_) => "frequency",
            Sought::PressureLoss => "pressure_loss",
            Sought::WallForce(_) => "wall_force",
            Sought::Swirl => "swirl",
            Sought::WallMoment { .. } => "wall_moment",
            Sought::OutflowTemperature => "outflow_temperature",
            Sought::UnevenTemperature => "uneven_temperature",
            Sought::HottestWall => "hottest_wall",
            Sought::WallHeat => "wall_heat",
        }
    }
}

/// Numbers of a study by their names (`analysis::Gives`, and the mass), and the
/// result that stands behind each.
static NUMBERS: &[(&str, Sought)] = &[
    ("max_von_mises", Sought::Stress),
    ("max_displacement", Sought::Displacement(None)),
    ("mass", Sought::Mass),
    ("highest_temperature", Sought::HighestTemperature),
    ("load_factor", Sought::LoadFactor(1)),
    ("pressure_loss", Sought::PressureLoss),
    // One number only when the study has one mode.
    ("frequencies", Sought::Frequency(1)),
];

impl Sought {
    /// The result behind number `id` of a study, when there is one.
    pub(crate) fn behind(id: &str) -> Option<Sought> {
        NUMBERS.iter().find(|n| n.0 == id).map(|n| n.1)
    }
}

/// Works out the result on the study of `job` as it is, computed again as far
/// as needed. `bodies` are those of [`Job::bodies`]; the pieces that come back
/// name a body by its place in them.
pub(crate) type Adjoint =
    fn(&Job, &[BodyOf], Sought, &mut Watch) -> Result<Sensitivity, AnalysisError>;

struct Follows {
    of: fn(StudyKind) -> bool,
    /// Those of [`Sought::id`] it can follow.
    results: &'static [&'static str],
    /// What of other studies may go into the study; how that changes is the
    /// engine's to know.
    takes: &'static [&'static str],
    by: Adjoint,
}

static ENGINES: &[Follows] = &[
    Follows {
        of: |kind| matches!(kind, StudyKind::Static),
        results: &[
            "stress",
            "stress_near",
            "displacement",
            "compliance",
            "reaction",
            "load_factor",
        ],
        takes: &[TEMPERATURE],
        by: static_adjoint::sensitivity,
    },
    Follows {
        of: |kind| matches!(kind, StudyKind::Buckling { .. }),
        results: &["load_factor"],
        takes: &[LOADED],
        by: static_adjoint::of_buckling,
    },
    Follows {
        of: |kind| matches!(kind, StudyKind::HeatSteady),
        results: &["highest_temperature", "temperature", "mean_temperature"],
        takes: &[],
        by: heat_adjoint::sensitivity,
    },
    Follows {
        of: |kind| matches!(kind, StudyKind::Frequency { .. }),
        results: &["frequency"],
        takes: &[],
        by: frequency_adjoint::sensitivity,
    },
    Follows {
        of: |kind| matches!(kind, StudyKind::FlowThrough(_)),
        results: &[
            "pressure_loss",
            "unevenness",
            "swirl",
            "outflow_temperature",
            "uneven_temperature",
            "hottest_wall",
            "wall_heat",
        ],
        takes: &[],
        by: super::flow::adjoint::sensitivity,
    },
    Follows {
        of: |kind| matches!(kind, StudyKind::FlowAround(_)),
        results: &["wall_force", "wall_moment", "hottest_wall", "wall_heat"],
        takes: &[],
        by: super::flow::adjoint::sensitivity,
    },
];

/// The engine for `sought` of a study of `kind`; none: there is none yet. The
/// mass needs none: it follows from the skin alone. With it what of other
/// studies may go into the study.
pub(crate) fn of(kind: StudyKind, sought: Sought) -> Option<(Adjoint, &'static [&'static str])> {
    let mut all = ENGINES.iter();
    let own = all.find(|e| (e.of)(kind) && e.results.contains(&sought.id()));
    own.map(|e| (e.by, e.takes))
}

/// Can the result with this name be followed for any kind of study?
pub(crate) fn is_offered(result: &str) -> bool {
    result == Sought::Mass.id() || ENGINES.iter().any(|e| e.results.contains(&result))
}

/// The one solid a study is about, for engines that follow no connections.
pub(super) fn one_solid<'a>(job: &Job, bodies: &[BodyOf<'a>]) -> Result<&'a Shape, AnalysisError> {
    if job.study.refine.is_some() {
        return Err(AnalysisError::Condition(format!(
            "{} refines its mesh step by step, and how its result changes with the shape is only \
             followed on one mesh: switch that off and give the size of the elements",
            job.study.name
        )));
    }
    match bodies {
        [one] if one.id.is_none() => Ok(one.solid),
        _ => Err(AnalysisError::Condition(format!(
            "{} is about bodies that are joined: how their connections change with the shape is \
             not computed yet. Take one part by itself",
            job.study.name
        ))),
    }
}
