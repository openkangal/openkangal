// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the loads are called (docs/design/analysis-options.md, "Loads").

use super::Load;

impl Load {
    /// The base name of a load of this kind: `Pressure.1`.
    #[doc(hidden)]
    pub fn base(self) -> &'static str {
        match self {
            Load::Pressure(_) | Load::NormalForce(_) => "Pressure",
            Load::DistributedForce(_) => "Distributed Force",
            Load::Remote { .. } => "Force and Moment",
            Load::Bearing(_) => "Bearing Load",
            Load::Liquid { .. } => "Liquid Pressure",
            Load::Acceleration(_) => "Acceleration",
            Load::Rotation { .. } => "Rotation",
            Load::Temperature(_) => "Temperature Change",
            Load::FixedTemperature(_) => "Fixed Temperature",
            Load::HeatFlow(_) | Load::HeatFlux(_) => "Heat Flow",
            Load::Convection { .. } | Load::StillAir { .. } => "Convection",
            Load::Radiation { .. } => "Radiation",
            Load::HeatSource(_) => "Heat Source",
            Load::FrictionHeat(_) => "Friction Heat",
            Load::HeatSymmetry => "Symmetry Plane",
            Load::MovingHeat(_) => "Moving Heat",
            Load::Voltage(_) => "Voltage",
            Load::Current { .. } => "Electric Current",
            Load::Inlet { .. } => "Inlet",
            Load::OpenEnd { .. } => "Opening",
            Load::MovingWall { .. } => "Wall",
            Load::Zone(_) => "Flow Zone",
            Load::Form(f) => f.of.base,
        }
    }

    /// The command that makes it, which is also its icon.
    #[doc(hidden)]
    pub fn command(self) -> &'static str {
        match self {
            Load::Pressure(_) | Load::NormalForce(_) => "ana_pressure",
            Load::DistributedForce(_) => "ana_force",
            Load::Remote { .. } => "ana_remote",
            Load::Bearing(_) => "ana_bearing",
            Load::Liquid { .. } => "ana_liquid",
            Load::Acceleration(_) => "ana_acceleration",
            Load::Rotation { .. } => "ana_rotation",
            Load::Temperature(_) => "ana_temperature",
            Load::FixedTemperature(_) => "ana_fixed_temperature",
            Load::HeatFlow(_) | Load::HeatFlux(_) => "ana_heat_flow",
            Load::Convection { .. } | Load::StillAir { .. } => "ana_convection",
            Load::Radiation { .. } => "ana_radiation",
            Load::HeatSource(_) => "ana_heat_source",
            Load::FrictionHeat(_) => "ana_friction_heat",
            Load::HeatSymmetry => "ana_heat_symmetry",
            Load::MovingHeat(_) => "ana_moving_heat",
            Load::Voltage(_) => "ana_voltage",
            Load::Current { .. } => "ana_electric_current",
            Load::Inlet { .. } => "ana_inlet",
            Load::OpenEnd { .. } => "ana_open_end",
            Load::MovingWall { .. } => "ana_moving_wall",
            Load::Zone(_) => "ana_flow_zone",
            Load::Form(f) => f.of.command,
        }
    }
}
