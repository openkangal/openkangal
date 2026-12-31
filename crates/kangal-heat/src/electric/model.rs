// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conductors, what drives the current, and what comes out.

use crate::curve::{Amount, Curve};
use crate::model::Face;

/// The electric side of the bodies of a heat model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Circuit {
    /// Of each body, over its temperature in K, S/mm; `None`: an insulator.
    pub conductivity: Vec<Option<Curve>>,
    pub terminals: Vec<Terminal>,
    /// Bodies pass current to each other only here.
    pub contacts: Vec<ElectricContact>,
    /// Of each body, over its temperature in K, V/K: what a slope of the
    /// temperature drives. Empty: nothing anywhere.
    pub seebeck: Vec<Option<Curve>>,
}

impl Circuit {
    /// Do the temperatures drive a current?
    pub(crate) fn is_driven_by_warmth(&self) -> bool {
        self.seebeck.iter().any(Option::is_some)
    }
}

/// Faces at which current enters or leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Terminal {
    pub name: String,
    pub faces: Vec<Face>,
    pub drive: Drive,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Drive {
    /// V, the same all over the faces.
    Voltage(Amount),
    /// A, into the bodies, even over the area of the faces.
    Current(Amount),
    /// A, into the bodies through all the faces together, which have one
    /// voltage: a cable shoe, or a thick busbar that is not in the model.
    CurrentAtOneVoltage(Amount),
}

/// Two groups of faces that lie on each other.
#[derive(Clone, Debug, PartialEq)]
pub struct ElectricContact {
    pub name: String,
    pub first: Vec<Face>,
    pub second: Vec<Face>,
    /// S/mm²; `None`: no resistance.
    pub conductance: Option<f64>,
    /// As [`crate::HeatContact::reach`].
    pub reach: Option<f64>,
}

/// What a contact carries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Joint {
    /// From the first faces to the second, A.
    pub current: f64,
    /// The mean voltage across it, V.
    pub drop: f64,
    pub area: f64,
}

/// Potential and current at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElectricState {
    /// V, at the nodes of each body; empty for insulators.
    pub voltage: Vec<Vec<f64>>,
    /// A/mm², at the nodes of each body: the mean of the elements there;
    /// empty for insulators.
    pub density: Vec<Vec<[f64; 3]>>,
    /// Into the bodies through each terminal, A.
    pub currents: Vec<f64>,
    /// The voltage of each terminal, V: the one it has everywhere, or the
    /// mean where only its current is given.
    pub levels: Vec<f64>,
    pub contacts: Vec<Joint>,
    /// What the terminals bring in, W.
    pub power: f64,
    /// The heat made in the conductors and contacts, mW, at the nodes of
    /// each body.
    pub heat: Vec<Vec<f64>>,
    /// The estimated error of the current density, as a part of it.
    pub density_error: f64,
}

impl ElectricState {
    /// The resistance (Ω) between two terminals through which one current
    /// runs; `None` when none does.
    pub fn resistance(&self, from: usize, to: usize) -> Option<f64> {
        let current = 0.5 * (self.currents.get(from)? - self.currents.get(to)?);
        let drop = self.levels[from] - self.levels[to];
        (current != 0.0).then_some(drop / current)
    }
}
