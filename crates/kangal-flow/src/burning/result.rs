// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is told of a flow that burns.

use super::field::{BurningField, Moves};
use crate::Place;
use kangal_burn::Gas;
use std::collections::BTreeMap;

/// Lists by cell; parts of the mass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Burnt {
    /// Fuel that is not burnt yet.
    pub unburnt: Vec<f64>,
    pub monoxide: Vec<f64>,
    pub oxygen: Vec<f64>,
    /// Heat that burning gives, W/m³.
    pub released: Vec<f64>,
    /// kg/m³
    pub density: Vec<f64>,
    /// Heat of the fuel that enters, W, and what burning gives of it.
    pub fed: f64,
    pub power: f64,
    pub openings: Vec<BurntOpening>,
}

/// The gas that passes an opening. All zero where as much enters as leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurntOpening {
    pub place: Place,
    /// Into the region, kg/s.
    pub mass_flow: f64,
    /// Fuel that enters, kg/s.
    pub fuel_enters: f64,
    /// Of what leaves: parts of the mass, and carbon monoxide and oxygen also as parts of
    /// the dry gas by amount.
    pub unburnt: f64,
    pub monoxide: f64,
    pub dry_monoxide: f64,
    pub dry_oxygen: f64,
    /// Of what leaves: the hottest, and how far the temperature is off its mean on the
    /// average (root of the mean square), K.
    pub hottest: f64,
    pub uneven: f64,
}

/// Sums over what leaves at a place.
#[derive(Default)]
struct Leaves {
    enters: f64,
    fuel: f64,
    mass: f64,
    unburnt: f64,
    /// mol
    monoxide: f64,
    oxygen: f64,
    dry: f64,
    warm: [f64; 2],
    hottest: f64,
}

impl BurningField {
    pub fn outcome(&self, flow: &Moves, density: &[f64]) -> Burnt {
        let mut places: BTreeMap<Place, Leaves> = BTreeMap::new();
        for (i, c, _) in flow.cells.outer() {
            if !flow.edges.meets[i].is_opening() {
                continue;
            }
            let at = places.entry(flow.cells.bounds[i].place).or_default();
            let out = flow.state.flux_out[i];
            if out <= 0.0 {
                at.enters -= out;
                at.fuel -= out * self.brings[i].0.unburnt;
                continue;
            }
            let (m, t) = (self.mixture(c), self.t[c]);
            at.mass += out;
            at.unburnt += out * m.get(self.burning.fuel.gas()) * self.burning.fuel.gas().mass();
            at.monoxide += out * m.get(Gas::CarbonMonoxide);
            at.oxygen += out * m.get(Gas::Oxygen);
            at.dry += out * (m.amount() - m.get(Gas::Steam));
            at.warm[0] += out * t;
            at.warm[1] += out * t * t;
            at.hottest = at.hottest.max(t - self.burning.zero);
        }
        let fed = places.values().map(|l| l.fuel).sum::<f64>() * self.chemistry.heat[0];
        let openings = places.into_iter().map(|(place, l)| {
            let mass = l.mass.max(f64::MIN_POSITIVE);
            let dry = l.dry.max(f64::MIN_POSITIVE);
            let mean = l.warm[0] / mass;
            BurntOpening {
                place,
                mass_flow: l.enters - l.mass,
                fuel_enters: l.fuel,
                unburnt: l.unburnt / mass,
                monoxide: l.monoxide * Gas::CarbonMonoxide.mass() / mass,
                dry_monoxide: l.monoxide / dry,
                dry_oxygen: l.oxygen / dry,
                hottest: l.hottest,
                uneven: (l.warm[1] / mass - mean * mean).max(0.0).sqrt(),
            }
        });
        let of = |g: Gas| -> Vec<f64> {
            (0..self.t.len())
                .map(|i| self.mixture(i).get(g) * g.mass())
                .collect()
        };
        Burnt {
            unburnt: of(self.burning.fuel.gas()),
            monoxide: of(Gas::CarbonMonoxide),
            oxygen: of(Gas::Oxygen),
            power: (self.released.iter().zip(flow.cells.volume))
                .map(|(q, v)| q * v)
                .sum(),
            released: self.released.clone(),
            density: density.to_vec(),
            openings: openings.collect(),
            fed,
        }
    }

    /// The part of the gas that came with the fuel.
    pub fn stream(&self) -> &[f64] {
        &self.stream.value
    }

    /// To begin another round from.
    pub fn as_start(&self) -> Vec<[f64; 3]> {
        (0..self.t.len())
            .map(|i| {
                let p = self.parts(i);
                [p.stream, p.unburnt, p.monoxide]
            })
            .collect()
    }
}
