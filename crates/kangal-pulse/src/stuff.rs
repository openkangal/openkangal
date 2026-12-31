// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a brick is made of.

/// A part of a permittivity that follows the field late (P. Debye).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// What it adds to the permittivity in a steady field.
    pub share: f64,
    /// Hz: here half of it is left. `1 / (2π T)` of its rest time `T`.
    pub at: f64,
}

/// What a wave goes through.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    /// Over that of empty space, far above all of `rests`.
    pub permittivity: f64,
    /// Over that of empty space.
    pub permeability: f64,
    /// S/mm.
    pub conductivity: f64,
    pub rests: Vec<Rest>,
    /// By what the permittivity, rests included, is multiplied along X, Y and Z.
    pub along: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stuff {
    /// Nothing gets in, and nothing is lost at it.
    Metal,
    Wave(Wave),
}

impl Wave {
    pub const EMPTY: Wave = Wave {
        permittivity: 1.0,
        permeability: 1.0,
        conductivity: 0.0,
        rests: Vec::new(),
        along: [1.0; 3],
    };

    pub(crate) fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let rest = |r: &Rest| r.share >= 0.0 && r.share.is_finite() && good(r.at);
        // Below 1 the usual step in time would be too long.
        let least = self.along.iter().all(|a| a * self.permittivity >= 0.999);
        least
            && self.permittivity.is_finite()
            && self.along.iter().all(|a| good(*a))
            && self.permeability >= 0.999
            && self.permeability.is_finite()
            && self.conductivity >= 0.0
            && self.conductivity.is_finite()
            && self.rests.iter().all(rest)
    }
}
