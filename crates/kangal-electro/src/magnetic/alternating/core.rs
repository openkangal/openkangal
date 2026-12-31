// SPDX-License-Identifier: AGPL-3.0-or-later
//! What ferrite and powder lose, by the law of three numbers of
//! C. P. Steinmetz (Trans. AIEE 9 (1892) 3): `p = p0 (f / f0)^α (B̂ / B0)^β`,
//! for a flux density that swings as a sine about 0.

use super::result::Phasor;
use kangal_field::vec3::dot;

/// The loss of a core at one point of its data sheet and how it goes on
/// from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoreLoss {
    /// W/mm³ at the point.
    pub density: f64,
    /// Hz.
    pub frequency: f64,
    /// The peak of the swing, V·s/mm².
    pub flux: f64,
    /// The exponents of the frequency and of the flux density.
    pub powers: [f64; 2],
}

impl CoreLoss {
    pub(super) fn is_usable(&self) -> bool {
        let positive = |v: f64| v > 0.0 && v.is_finite();
        self.density >= 0.0
            && self.density.is_finite()
            && positive(self.frequency)
            && positive(self.flux)
            && self.powers.into_iter().all(positive)
    }

    /// W/mm³ at `frequency`, with the peak `flux` of the swing.
    pub fn at(&self, frequency: f64, flux: f64) -> f64 {
        let [of_frequency, of_flux] = self.powers;
        self.density
            * (frequency / self.frequency).powf(of_frequency)
            * (flux / self.flux).powf(of_flux)
    }
}

/// The longest a vector gets on its way, given by its effective parts: the
/// long half axis of the ellipse it draws.
pub fn peak([a, b]: &Phasor) -> f64 {
    let [aa, bb, ab] = [dot(*a, *a), dot(*b, *b), dot(*a, *b)];
    (aa + bb + (aa - bb).hypot(2.0 * ab)).sqrt()
}
