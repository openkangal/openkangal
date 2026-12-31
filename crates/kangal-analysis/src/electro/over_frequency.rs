// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an alternating field says at each of several frequencies: the lines
//! over the frequency (docs/design/electro.md, "Over the frequency").

use super::alternating::{AlternatingCase, Driven};
use super::alternating_result::{bodies_of, heat, losses, windings, AlternatingBodyResult};
use super::space::Space;
use kangal_electro::magnetic::{AlternatingModel, AlternatingState};

/// The answer at one frequency, without its pictures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtFrequency {
    /// Hz.
    pub frequency: f64,
    /// Of each winding, in the order of the result: Ω, when the wire has a
    /// resistivity, and H.
    pub windings: Vec<(Option<f64>, f64)>,
    /// Ω, by rows: as [`super::AlternatingResult::impedance`].
    pub impedance: Vec<Vec<[f64; 2]>>,
    /// W, of all bodies whose loss is known.
    pub loss: f64,
    /// The size of the elements over the skin of the body they follow worst.
    pub skin_ratio: Option<f64>,
}

impl AtFrequency {
    /// `case`: with this frequency.
    pub(super) fn of(
        case: &AlternatingCase,
        space: &Space,
        model: &AlternatingModel,
        named: &[Driven],
        state: &AlternatingState,
    ) -> AtFrequency {
        let losses = losses(space, &heat(space, named, state));
        let bodies = bodies_of(case, space, model, named, state, &losses);
        let (windings, impedance) = windings(case, space, named, state);
        AtFrequency {
            frequency: case.frequency,
            windings: (windings.iter())
                .map(|w| (w.resistance, w.inductance))
                .collect(),
            impedance,
            loss: bodies.iter().filter_map(|b| b.loss).sum(),
            skin_ratio: worst_skin(&bodies).map(|(_, ratio)| ratio),
        }
    }
}

/// The body whose elements follow its skin worst, among those that make a
/// part of the heat worth counting.
pub fn worst_skin(bodies: &[AlternatingBodyResult]) -> Option<(&AlternatingBodyResult, f64)> {
    let whole: f64 = bodies.iter().filter_map(|b| b.loss).sum();
    let counts = bodies
        .iter()
        .filter(|b| b.loss.unwrap_or(0.0) > 0.01 * whole);
    let with = counts.filter_map(|b| Some((b, b.skin?.ratio)));
    with.max_by(|a, b| a.1.total_cmp(&b.1))
}
