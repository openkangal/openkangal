// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each piece of the boundary does.

use super::case::{End, TwoFluids};
use crate::{Mesh, Place};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Rim {
    /// A wall the fluids stick to.
    Sticks,
    /// Nothing passes and nothing rubs.
    Slides,
    /// Still fluid of this pressure stands behind it, Pa, with this share of liquid.
    Open { pressure: f64, liquid: f64 },
    /// So fast it comes in, m/s, with this share of liquid, from one time to another.
    Passes {
        speed: f64,
        liquid: f64,
        from: f64,
        to: f64,
    },
}

impl Rim {
    /// m/s into the room; `None` where the pressure says it.
    pub fn comes(&self, time: f64) -> Option<f64> {
        // A step that ends with the inflow ends there but for its rounding.
        let near = |t: f64| t - 1e-9 * t.abs();
        match *self {
            Rim::Open { .. } => None,
            Rim::Passes {
                speed, from, to, ..
            } if time >= near(from) && time < near(to) => Some(speed),
            _ => Some(0.0),
        }
    }

    /// The next time after `time` at which an inflow begins or ends, s.
    pub fn turns(&self, time: f64) -> f64 {
        let Rim::Passes { from, to, .. } = *self else {
            return f64::INFINITY;
        };
        let later = |t: &f64| *t > time + 1e-9 * t.abs();
        [from, to]
            .into_iter()
            .filter(later)
            .fold(f64::INFINITY, f64::min)
    }

    /// The share of liquid in what comes in.
    pub fn liquid(&self) -> f64 {
        match *self {
            Rim::Open { liquid, .. } | Rim::Passes { liquid, .. } => liquid,
            _ => 0.0,
        }
    }
}

pub(super) fn rims(mesh: &Mesh, case: &TwoFluids) -> Vec<Rim> {
    let mut areas: BTreeMap<Place, f64> = BTreeMap::new();
    for b in &mesh.bounds {
        *areas.entry(b.place).or_default() += b.area.length();
    }
    let of = |place: Place| {
        let end = case.ends.iter().rev().find(|e| e.0 == place).map(|e| e.1);
        match end {
            Some(End::Open(pressure)) => Rim::Open {
                pressure,
                liquid: 0.0,
            },
            // What stands behind it is said step by step (`levels`).
            Some(End::Level(level)) => Rim::Open {
                pressure: level.pressure,
                liquid: 0.0,
            },
            Some(End::Passes {
                volume,
                liquid,
                from,
                to,
            }) => Rim::Passes {
                speed: volume / areas[&place],
                liquid,
                from,
                to,
            },
            None if case.sticks && matches!(place, Place::Wall(_)) => Rim::Sticks,
            None => Rim::Slides,
        }
    };
    let known: BTreeMap<Place, Rim> = areas.keys().map(|p| (*p, of(*p))).collect();
    mesh.bounds.iter().map(|b| known[&b.place]).collect()
}
