// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hose (Part Design, docs/design/pipes.md): a tube of a fixed length between
//! two couplings, of which the second may go to other places. The feature
//! keeps the couplings and the places; the line at rest, its bends and its
//! twist are worked out at every update.
//!
//! Names of faces: `Side` of element 1 outside and 2 inside, `StartCap` and
//! `EndCap` of element 1.

mod solid;
#[cfg(test)]
mod tests;
mod worked;

pub use solid::{made, tool};
pub use worked::{worked, Finding, Laid, Worked};

use crate::cable_bundle::Down;
use crate::doc::{FeatureId, Reference};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hose {
    pub ends: [Coupling; 2],
    /// Other places of the second coupling, one after the other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<HosePlace>,
    /// Which one is made: 0 as the couplings are, `k` the place `k`.
    #[serde(default, skip_serializing_if = "is_none")]
    pub shown: usize,
    /// Between the couplings, mm (parameter `Length`).
    pub length: f64,
    /// So much longer it gets under pressure; below 0: shorter
    /// (`LengthChange`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub change: f64,
    /// mm (`Outer`, `Inner`).
    pub outer: f64,
    pub inner: f64,
    /// Straight on at each coupling, mm; `None`: as long as it is thick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub straight: Option<f64>,
    /// The least radius it may be bent to, mm; 0: not told (`LeastRadius`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub least: f64,
    /// So far it may be twisted from place to place, rad; 0: not told
    /// (`MostTwist`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub twist: f64,
    /// Of a metre with what is in it, g; 0: it has no weight (`Mass`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mass: f64,
    /// Against bending, N mm²; 0: not known (`Stiffness`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stiffness: f64,
    #[serde(default)]
    pub down: Down,
}

impl Default for Hose {
    fn default() -> Self {
        Hose {
            ends: [Coupling::default(), Coupling::default()],
            places: Vec::new(),
            shown: 0,
            length: 500.0,
            change: 0.0,
            outer: 20.0,
            inner: 12.0,
            straight: None,
            least: 0.0,
            twist: 0.0,
            mass: 0.0,
            stiffness: 0.0,
            down: Down::MinusZ,
        }
    }
}

/// An end of the hose.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coupling {
    /// Where it is without `place`, mm.
    pub at: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Reference>,
    /// Out of the coupling, into the hose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[f64; 3]>,
    /// Gives the direction in the place of `along`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    /// A mark on its side, to see how far the hose is twisted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<[f64; 3]>,
}

/// A place the second coupling goes to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HosePlace {
    pub at: [f64; 3],
    /// Absent: as the coupling is drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<[f64; 3]>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_none(v: &usize) -> bool {
    *v == 0
}

impl Hose {
    /// Features it is tied to.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.ends.iter().flat_map(|e| [&e.place, &e.direction]);
        picked.flatten().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        let picked = self.ends.iter_mut();
        picked
            .flat_map(|e| [&mut e.place, &mut e.direction])
            .flatten()
    }

    /// How far it goes straight on at each coupling, mm.
    pub fn straight_on(&self) -> f64 {
        self.straight.unwrap_or(self.outer)
    }
}
