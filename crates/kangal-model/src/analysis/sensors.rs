// SPDX-License-Identifier: AGPL-3.0-or-later
//! What can be watched in a study (docs/design/analysis-document.md,
//! "Sensors").

use super::{ItemId, Watched};
use serde::{Deserialize, Serialize};

/// A value of the solution watched in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorKind {
    MaxDisplacement,
    MaxVonMises,
    Energy,
    Mass,
    Frequencies,
    /// The yield strength over the largest von Mises stress.
    Safety,
    /// Both away from false peaks ([`super::StressPeaks`]).
    VonMisesAway,
    SafetyAway,
    /// The estimated error of the solution.
    Error,
    /// How many times the loads can grow until the part buckles.
    LoadFactor,
    /// The first speed at which unbalance shakes a rotor.
    CriticalSpeed,
    /// How much larger the loads of a fatigue case could be, and how often
    /// they can come.
    FatigueSafety,
    FatigueLife,
    /// What a sensor on a shaken part would feel, g.
    MaxAcceleration,
    /// The largest plastic strain of a nonlinear case, and how many times its
    /// loads could act.
    PlasticStrain,
    LoadReached,
    /// The largest force of the floor or wall in a drop or an impact.
    FloorForce,
    /// Of a flow: the total pressure it loses, how much of it enters, its
    /// largest speed, its force and that over its speed.
    PressureLoss,
    FlowRate,
    Fastest,
    FlowForce,
    DragNumber,
    /// The highest and the lowest temperature.
    Highest,
    Lowest,
    /// All the heat that goes in.
    HeatIn,
    /// A number of a described kind.
    Form(Watched),
}

impl SensorKind {
    /// The text key of its name in a list.
    #[doc(hidden)]
    pub fn key(self) -> &'static str {
        match self {
            SensorKind::MaxDisplacement => "ana_max_displacement",
            SensorKind::MaxVonMises => "ana_max_von_mises",
            SensorKind::Energy => "ana_energy",
            SensorKind::Mass => "ana_mass",
            SensorKind::Frequencies => "ana_frequencies",
            SensorKind::Safety => "ana_safety",
            SensorKind::VonMisesAway => "ana_max_von_mises_away",
            SensorKind::SafetyAway => "ana_safety_away",
            SensorKind::Error => "ana_error",
            SensorKind::Highest => "ana_highest",
            SensorKind::Lowest => "ana_lowest",
            SensorKind::HeatIn => "ana_heat_in",
            SensorKind::LoadFactor => "ana_load_factor",
            SensorKind::CriticalSpeed => "ana_critical_speed",
            SensorKind::FatigueSafety => "ana_fatigue_safety",
            SensorKind::FatigueLife => "ana_life",
            SensorKind::MaxAcceleration => "ana_max_acceleration",
            SensorKind::PlasticStrain => "ana_plastic_strain",
            SensorKind::LoadReached => "ana_load_reached",
            SensorKind::FloorForce => "ana_floor_force",
            SensorKind::PressureLoss => "ana_flow_loss",
            SensorKind::FlowRate => "ana_flow_rate",
            SensorKind::Fastest => "ana_flow_fastest",
            SensorKind::FlowForce => "ana_flow_force",
            SensorKind::DragNumber => "ana_flow_drag",
            SensorKind::Form(w) => w.given().map_or("", |g| g.name),
        }
    }

    pub fn base(self) -> &'static str {
        match self {
            SensorKind::MaxDisplacement => "Largest Displacement",
            SensorKind::MaxVonMises => "Largest von Mises",
            SensorKind::Energy => "Energy",
            SensorKind::Mass => "Mass",
            SensorKind::Frequencies => "Frequencies",
            SensorKind::Safety => "Safety Factor",
            SensorKind::VonMisesAway => "Largest away from False Peaks",
            SensorKind::SafetyAway => "Safety away from False Peaks",
            SensorKind::Error => "Estimated Error",
            SensorKind::Highest => "Highest Temperature",
            SensorKind::Lowest => "Lowest Temperature",
            SensorKind::HeatIn => "Heat In",
            SensorKind::LoadFactor => "Buckling Factor",
            SensorKind::CriticalSpeed => "Critical Speed",
            SensorKind::FatigueSafety => "Fatigue Safety",
            SensorKind::FatigueLife => "Life",
            SensorKind::MaxAcceleration => "Largest Acceleration",
            SensorKind::PlasticStrain => "Largest Plastic Strain",
            SensorKind::LoadReached => "Load Reached",
            SensorKind::FloorForce => "Largest Force of the Blow",
            SensorKind::PressureLoss => "Pressure Loss",
            SensorKind::FlowRate => "Flow Rate",
            SensorKind::Fastest => "Largest Speed",
            SensorKind::FlowForce => "Force of the Flow",
            SensorKind::DragNumber => "Drag Number",
            SensorKind::Form(w) => w.given().map_or("Value", |g| g.base),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sensor {
    pub id: ItemId,
    pub name: String,
    pub what: SensorKind,
}
