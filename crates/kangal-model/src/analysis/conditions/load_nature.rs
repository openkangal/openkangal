// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which studies a load belongs to and what it needs of the part
//! (docs/design/analysis-options.md, "Loads").

use super::{FacesNeeded, Load};
use crate::analysis::{Sees, BLADED_DISC, FREE_PART, MOVED_PART};
use crate::units::Quantity;

impl Load {
    /// Is it one of a study of heat?
    pub fn is_heat(&self) -> bool {
        matches!(
            self,
            Load::FixedTemperature(_)
                | Load::HeatFlow(_)
                | Load::HeatFlux(_)
                | Load::Convection { .. }
                | Load::Radiation { .. }
                | Load::HeatSource(_)
                | Load::StillAir { .. }
                | Load::FrictionHeat(_)
                | Load::HeatSymmetry
                | Load::MovingHeat(_)
                | Load::Voltage(_)
                | Load::Current { .. }
        )
    }

    /// What the values measure by which it can differ from place to place
    /// ([`crate::analysis::Varies`]); `None`: it cannot.
    pub fn varies_in(&self) -> Option<Quantity> {
        Some(match self {
            Load::Pressure(_) => Quantity::Pressure,
            Load::HeatFlux(_) => Quantity::HeatFlux,
            Load::Convection { .. } => Quantity::HeatTransfer,
            // They are added to its own.
            Load::FixedTemperature(_) => Quantity::TemperatureDifference,
            _ => return None,
        })
    }

    /// Does fluid pass there?
    pub fn is_of_flow(&self) -> bool {
        matches!(self, Load::Inlet { .. } | Load::OpenEnd { .. })
    }

    /// Does it make a zone of a body?
    pub fn is_zone(&self) -> bool {
        matches!(self, Load::Zone(_)) || self.is_form(BLADED_DISC.id)
    }

    /// Does it say what a wall does to a flow along it?
    pub fn is_at_wall(&self) -> bool {
        matches!(
            self,
            Load::MovingWall { .. }
                | Load::FixedTemperature(_)
                | Load::HeatFlow(_)
                | Load::HeatFlux(_)
                | Load::Convection { .. }
                | Load::HeatSource(_)
        )
    }

    /// Does it push, pull or strain a body?
    pub fn is_of_structure(&self) -> bool {
        !self.is_heat()
            && !self.is_of_flow()
            && !matches!(
                self,
                Load::MovingWall { .. } | Load::Zone(_) | Load::Form(_)
            )
    }

    /// Does the part exchange heat with something of a known temperature
    /// through it?
    pub fn sets_temperature(&self) -> bool {
        match self {
            Load::FixedTemperature(_) | Load::StillAir { .. } => true,
            Load::Convection { film: much, .. } => *much > 0.0,
            Load::Radiation {
                emissivity, sees, ..
            } => *emissivity > 0.0 && *sees != Sees::Closed,
            Load::Form(_) => self.is_described_film(),
            _ => false,
        }
    }

    pub fn faces(&self) -> FacesNeeded {
        match self {
            Load::Rotation { .. } => FacesNeeded::Axis,
            Load::HeatSource(_) => FacesNeeded::Bodies,
            Load::Form(f) => f.of.faces,
            Load::Acceleration(_) | Load::Temperature(_) => FacesNeeded::None,
            _ => FacesNeeded::Some,
        }
    }

    /// Does the density of the material count for it?
    pub fn needs_density(&self) -> bool {
        if let Load::Form(f) = self {
            let of = |id| f.settings.chosen(id);
            if f.of.id == MOVED_PART.id {
                return of("course") == "flow" && of("weighed") == "material";
            }
        }
        matches!(self, Load::Acceleration(_) | Load::Rotation { .. }) || self.is_form(FREE_PART.id)
    }
}
