// SPDX-License-Identifier: AGPL-3.0-or-later
//! What drives the modes, and what is asked of the response.

use crate::{Curve, ResponseError};

/// What moves: the displacement or how fast it changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quantity {
    /// Also strains and stresses.
    #[default]
    Displacement,
    Velocity,
    Acceleration,
}

impl Quantity {
    /// How many times it is derived from the displacement.
    pub(crate) fn order(self) -> usize {
        self as usize
    }
}

/// Where the motion is seen from; both are the same when no base moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    /// From the moving base: what strains the structure.
    #[default]
    Relative,
    /// From outside: what a sensor on it feels.
    Absolute,
}

/// How a structure is driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// By loads.
    Force,
    /// By the motion of what holds it, all supports alike; the curve gives
    /// this quantity.
    Base(Quantity),
}

/// Loads with one common course, or the motion of the base.
#[derive(Clone, Debug)]
pub struct Excitation {
    /// Per mode the force on it when the curve is at 1: the shape, scaled to
    /// a modal mass of 1, times the loads. For a base minus the shape times
    /// the mass times the motion of the whole by 1.
    pub forces: Vec<f64>,
    pub drive: Drive,
    /// The value over the time (s) or the frequency (Hz): the amplitude, for
    /// random vibration the density of the squares per Hz. Beyond its ends a
    /// table keeps its value, except for random vibration, which has none
    /// there.
    pub curve: Curve,
    /// How far it runs ahead of the other loads, radians; for harmonic
    /// loads only.
    pub phase: f64,
}

impl Excitation {
    pub(crate) fn check(&self, modes: usize) -> Result<(), ResponseError> {
        check_forces(&self.forces, modes)?;
        if self.phase.is_finite() {
            Ok(())
        } else {
            Err(ResponseError::BadValue("the phase of a load"))
        }
    }
}

pub(crate) fn check_forces(forces: &[f64], modes: usize) -> Result<(), ResponseError> {
    if forces.len() != modes {
        return Err(ResponseError::WrongLength {
            what: "the forces on the modes",
            expected: modes,
            got: forces.len(),
        });
    }
    if forces.iter().all(|f| f.is_finite()) {
        Ok(())
    } else {
        Err(ResponseError::BadValue("a force on a mode"))
    }
}

/// The order of the patterns and their weights: the modes, then the rest of
/// each excitation, then what each carries along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub modes: usize,
    pub excitations: usize,
}

impl Layout {
    /// How many patterns there are.
    pub fn count(&self) -> usize {
        self.modes + 2 * self.excitations
    }

    pub fn rest(&self, excitation: usize) -> usize {
        self.modes + excitation
    }

    pub fn carried(&self, excitation: usize) -> usize {
        self.modes + self.excitations + excitation
    }
}
