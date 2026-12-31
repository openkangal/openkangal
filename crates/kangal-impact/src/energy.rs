// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the energy is and where it went.

use crate::bodies::{Bodies, State};
use crate::vec3::dot;

/// Energies at one time. What came in is `start` and `loads`; the others must
/// add up to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Energies {
    /// Of the motion at the start and the strain given with it.
    pub start: f64,
    /// The work of loads, closed rooms, weight and moved supports.
    pub loads: f64,
    pub kinetic: f64,
    /// Kept by elastic strain.
    pub elastic: f64,
    /// Taken by plastic flow.
    pub plastic: f64,
    /// Kept in the springs of contacts, which should be little.
    pub contact: f64,
    /// Taken by friction.
    pub friction: f64,
    /// Taken by the viscosity that smooths waves.
    pub smoothing: f64,
    /// Taken by the damping asked for.
    pub damping: f64,
    /// Gone with broken elements, and with glue and links that let go.
    pub broken: f64,
}

impl Energies {
    /// All that came in.
    pub fn brought(&self) -> f64 {
        self.start + self.loads
    }

    pub fn found(&self) -> f64 {
        self.kinetic
            + self.elastic
            + self.plastic
            + self.contact
            + self.friction
            + self.smoothing
            + self.damping
            + self.broken
    }
}

pub(crate) fn kinetic(bodies: &Bodies, state: &State) -> f64 {
    let each = bodies.inertia.iter().zip(&bodies.led).zip(&state.v);
    let goes: f64 = each
        .map(|((m, led), v)| 0.5 * (m + led) * dot(*v, *v))
        .sum();
    let each = bodies.turning.iter().zip(&state.turning);
    let turns: f64 = each.map(|(i, w)| 0.5 * i * dot(*w, *w)).sum();
    goes + turns
}

/// The plastic work of each body, broken elements too.
pub(crate) fn plastic(bodies: &Bodies, state: &State) -> Vec<f64> {
    let each = bodies.solids.iter().zip(&state.cells);
    each.map(|(solid, cells)| {
        let own = cells.iter().enumerate();
        own.map(|(e, cell)| solid.volume(e) * solid.flowed(e, cell)[1])
            .sum()
    })
    .collect()
}
