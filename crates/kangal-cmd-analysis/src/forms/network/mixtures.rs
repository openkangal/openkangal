// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gases that are mixed into a circuit: vapour, and what a fuel leaves.

use super::asked::{Asked, Component, MPA};
use kangal_analysis::AnalysisError;
use kangal_network::part::Burning;
use kangal_network::{vapour_in_air, Fuel, Gas, Guest, Heat, Share, Substance};

/// What the circuit gets, by the names of the settings; none for one that
/// is no gas of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mixed {
    Steam,
    Burnt(Fuel),
}

pub(super) fn fuel(id: &str) -> Option<Fuel> {
    Some(match id {
        "hydrogen" => Fuel::Hydrogen,
        "methane" => Fuel::Methane,
        "propane" => Fuel::Propane,
        "kerosene" => Fuel::Kerosene,
        _ => return None,
    })
}

fn name(of: Mixed) -> &'static str {
    match of {
        Mixed::Steam => "water vapour",
        Mixed::Burnt(Fuel::Hydrogen) => "burnt hydrogen",
        Mixed::Burnt(Fuel::Methane) => "burnt methane",
        Mixed::Burnt(Fuel::Propane) => "burnt propane",
        Mixed::Burnt(Fuel::Kerosene) => "burnt kerosene",
    }
}

/// Only air can take a flame or hold a humidity.
fn is_air(fluid: &Substance) -> bool {
    matches!(fluid, Substance::Gas(g) if g.heat == Heat::Air)
}

impl Asked {
    /// The guest `of` in the fluid of point `point`; made when it is not
    /// there.
    fn guest(&mut self, c: &Component, point: &str, of: Mixed) -> Result<usize, AnalysisError> {
        let fluid = self.places.fluid(c.settings.count(point));
        if !is_air(&self.net.fluids[fluid]) {
            return Err(c.refuse(format!("{} is mixed only into air", name(of))));
        }
        let mut all = self.net.guests.iter();
        let there = all.position(|g| g.fluid == fluid && g.name == name(of));
        if let Some(there) = there {
            return Ok(there);
        }
        let gas = match of {
            Mixed::Steam => Gas::steam(),
            Mixed::Burnt(fuel) => Gas::burnt(fuel).map_err(|e| c.refuse(e))?,
        };
        self.net.guests.push(Guest {
            name: name(of).to_owned(),
            fluid,
            gas,
        });
        Ok(self.net.guests.len() - 1)
    }

    /// The vapour in what comes in at open end `c`, at node `node`.
    pub(super) fn humid(&mut self, c: &Component, node: usize) -> Result<(), AnalysisError> {
        let s = c.settings;
        let humidity = s.get("humidity");
        if humidity <= 0.0 {
            return Ok(());
        }
        let guest = self.guest(c, "point", Mixed::Steam)?;
        // With the pressure and temperature typed, also when one changes.
        let (p, t) = (s.get("pressure") * MPA, s.get("temperature"));
        self.net.shares.push(Share {
            node,
            guest,
            part: vapour_in_air(humidity, p, t),
        });
        Ok(())
    }

    /// The guest a flow source brings; none: more of the fluid.
    pub(super) fn brings(&mut self, c: &Component) -> Result<Option<usize>, AnalysisError> {
        let of = match c.settings.chosen("brings") {
            "steam" => Mixed::Steam,
            id => match fuel(id) {
                Some(fuel) => Mixed::Burnt(fuel),
                None => return Ok(None),
            },
        };
        self.guest(c, "point", of).map(Some)
    }

    /// What the flame of heater `c` leaves, with a fuel that is known.
    pub(super) fn leaves(&mut self, c: &Component, fuel: Fuel) -> Result<Burning, AnalysisError> {
        Ok(Burning {
            guest: self.guest(c, "from", Mixed::Burnt(fuel))?,
            air: fuel.air(),
        })
    }
}
