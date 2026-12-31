// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light as a wave in flat layers (docs/design/light-waves.md): what a stack
//! throws back, lets through and swallows ([`meet`]), a thick plate with a
//! stack on it ([`Plate`]), and the waves layers ([`guide`]) and round fibres
//! ([`fibre`]) carry along, and rods whose index changes inside ([`rod`]).
//!
//! The time factor is exp(-iωt): the index of what swallows light is n + ik
//! with k above 0. Layers are [`Film`]s, thick in nm.

pub mod fibre;
pub mod guide;
mod plate;
pub mod rod;
mod roots;

pub use plate::{Plate, Whole};

use crate::error::OpticsError;
use crate::surface::Film;
use kangal_response::Complex;
use std::f64::consts::TAU;

/// Which way the electric field swings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swing {
    /// Along the layers, square to the plane of incidence (s).
    Across,
    /// In the plane of incidence (p).
    Within,
}

impl Swing {
    pub const BOTH: [Swing; 2] = [Swing::Across, Swing::Within];
}

/// What a wave does at a stack.
#[derive(Clone, Debug, PartialEq)]
pub struct Met {
    /// The field along the layers thrown back and let through, against that
    /// of the wave that comes.
    pub back: Complex,
    pub on: Complex,
    /// Parts of the light.
    pub reflected: f64,
    pub passed: f64,
    /// What each layer keeps.
    pub taken: Vec<f64>,
}

/// n·cos in a medium of index `n`, when n·sin is `s`.
pub(crate) fn leaning(n: Complex, s: f64) -> Complex {
    (n * n - Complex::from(s * s)).root()
}

/// The magnetic field along the layers for an electric one of 1.
pub(crate) fn admits(n: Complex, s: f64, swing: Swing) -> Complex {
    let lean = leaning(n, s);
    match swing {
        Swing::Across => lean,
        Swing::Within => n * n / lean,
    }
}

/// A wave of the length `nm` on `films`, the first one met first, between
/// media of the indices `ends`; `s` is n·sin of its angle. The medium it
/// comes from swallows nothing.
///
/// From the lower face up only what gets smaller is used, so that a layer
/// may be as thick and dark as it likes (the matrices of the
/// textbooks grow without limit there).
pub fn meet(
    films: &[Film],
    ends: [Complex; 2],
    s: f64,
    nm: f64,
    swing: Swing,
) -> Result<Met, OpticsError> {
    let one = Complex::ONE;
    let [before, behind] = ends.map(|n| admits(n, s, swing));
    let mut below = behind;
    // For each layer from the lowest one on: the field at its lower face
    // against that at its upper one, and what it admits there.
    let mut seen = Vec::with_capacity(films.len());
    for f in films.iter().rev() {
        let n = Complex::new(f.index, f.loss);
        let own = admits(n, s, swing);
        let turn = (Complex::I * leaning(n, s) * (TAU * f.thick / nm)).exp();
        let thrown = (own - below) / (own + below);
        let round = thrown * turn * turn;
        let above = own * (one - round) / (one + round);
        seen.push((turn * (one + thrown) / (one + round), below));
        below = above;
    }
    let back = (before - below) / (before + below);
    let mut field = one + back;
    let through = |field: Complex, admitted: Complex| {
        let size = field.amplitude();
        size * size * admitted.re / before.re
    };
    let mut left = through(field, below);
    let mut taken = Vec::with_capacity(films.len());
    for (part, admitted) in seen.iter().rev() {
        field = field * *part;
        let next = through(field, *admitted);
        taken.push(left - next);
        left = next;
    }
    let size = back.amplitude();
    let all: f64 = size + left + taken.iter().sum::<f64>();
    if !all.is_finite() {
        return Err(OpticsError::Value(
            "the angle, which runs along a layer exactly,",
        ));
    }
    Ok(Met {
        back,
        on: field,
        reflected: size * size,
        passed: left,
        taken,
    })
}

#[cfg(test)]
mod tests;
