// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wall between hot gas and a coolant that passes it through many small holes
//! and then lies over it as a film, as one condition on its hot faces
//! (docs/design/heat.md, "Cooled walls"). The holes are not drawn: what they do
//! is spread over the faces.

use super::passing::pipe_film;
use kangal_flow::Fluid;
use std::f64::consts::PI;

/// Equal holes in a square pattern, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleRows {
    pub bore: f64,
    pub length: f64,
    /// From hole to hole.
    pub apart: f64,
}

/// What the coolant does once it is out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Covering {
    /// Nothing: it leaves elsewhere.
    None,
    /// It covers the wall as well as this, 0 to 1.
    Given(f64),
    /// Row after row lays its film over those before it. `mixing`: how fast hot
    /// gas mixes in; `gas_flux`: kg/(m²·s) of the gas along the wall.
    Rows { mixing: f64, gas_flux: f64 },
    /// It comes out evenly, as from a porous wall, and thickens the layer the
    /// heat has to cross.
    Even,
}

/// One state of such a wall; films in W/(m²·K), temperatures in K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CooledWall {
    pub gas_film: f64,
    pub gas: f64,
    pub coolant: f64,
    /// kg/(m²·s) of the coolant over the area of the wall.
    pub flux: f64,
    /// Of the coolant.
    pub fluid: Fluid,
    pub holes: HoleRows,
    pub covering: Covering,
}

/// More rows upstream are taken as so many.
const MOST_ROWS: usize = 500;

impl CooledWall {
    /// The part of the way from its own temperature to that of the wall that
    /// the coolant warms in the holes; and whether the formula was measured for
    /// such a flow.
    pub fn picked_up(&self) -> (f64, bool) {
        let HoleRows {
            bore,
            length,
            apart,
        } = self.holes;
        let carried = self.flux * self.fluid.heat_capacity;
        if carried <= 0.0 {
            return (0.0, true);
        }
        let area = 1e-6 * apart * apart;
        let (film, known) = pipe_film(&self.fluid, self.flux * area, bore, length);
        // The walls of a hole over the area it stands for.
        let inside = PI * bore * length * 1e-6 / area;
        (1.0 - (-film * inside / carried).exp(), known)
    }

    /// How well the film covers the wall `along` mm behind its first row.
    fn covered(&self, along: f64) -> f64 {
        match self.covering {
            Covering::None | Covering::Even => 0.0,
            Covering::Given(share) => share,
            Covering::Rows { mixing, gas_flux } => {
                if self.flux <= 0.0 || gas_flux <= 0.0 {
                    return 0.0;
                }
                let apart = self.holes.apart;
                let rows = ((along.max(0.0) / apart).floor() as usize + 1).min(MOST_ROWS);
                // A row is a slot with its flow: the mass over that of the gas
                // times the width, mm.
                let slot = self.flux * apart / gas_flux;
                // Between two rows as in the middle, so that the pattern itself
                // is not seen.
                let open = |row: usize| {
                    let behind = (row as f64 + 0.5) * apart;
                    1.0 - 1.0 / (1.0 + mixing * behind / slot)
                };
                1.0 - (0..rows).map(open).product::<f64>()
            }
        }
    }

    /// The film, W/(m²·K), and the temperature, K, that a wall sees `along` mm
    /// behind the first row: all heat the gas brings less what the coolant takes.
    pub fn seen(&self, along: f64) -> [f64; 2] {
        let (picked, _) = self.picked_up();
        let carried = self.flux * self.fluid.heat_capacity;
        let gas_film = match self.covering {
            Covering::Even if self.gas_film > 0.0 && carried > 0.0 => {
                let blown = carried / self.gas_film;
                self.gas_film * blown / blown.exp_m1()
            }
            _ => self.gas_film,
        };
        let covered = self.covered(along);
        // The film is as warm as the coolant leaves the holes, which follows
        // the wall: the balance stays a line in the temperature of the wall.
        let film = gas_film * (1.0 - covered * picked) + carried * picked;
        let from_gas = (1.0 - covered) * self.gas + covered * (1.0 - picked) * self.coolant;
        let brought = gas_film * from_gas + carried * picked * self.coolant;
        if film > 0.0 {
            [film, brought / film]
        } else {
            [0.0, self.gas]
        }
    }
}

#[cfg(test)]
#[path = "cooled_tests.rs"]
mod tests;
