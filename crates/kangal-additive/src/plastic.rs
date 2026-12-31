// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal and plastic that yield: what of a stress is too much goes as a
//! strain that stays (von Mises, no hardening; the radial return of Wilkins).

use kangal_topology::elastic::stiffness::von_mises;

/// What a material holds before it yields, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Yield {
    pub(crate) strength: f64,
    /// Its shear modulus.
    pub(crate) shear: f64,
}

/// The strain that stays when the stress `s` (`xx, yy, zz, yz, zx, xy`) comes
/// back to the strength, and by which part of it the stress was over.
pub(crate) fn flow(s: [f64; 6], yields: Yield) -> Option<([f64; 6], f64)> {
    let Yield { strength, shear } = yields;
    let equivalent = von_mises(s);
    let over = equivalent - strength;
    if over <= 0.0 {
        return None;
    }
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    let rate = 1.5 * over / (3.0 * shear) / equivalent;
    let strain = std::array::from_fn(|i| match i {
        0..3 => rate * (s[i] - mean),
        // As angles.
        _ => 2.0 * rate * s[i],
    });
    Some((strain, over / strength))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pulled_bar_keeps_the_strain_over_its_yield() {
        let flow = |s| {
            let (strength, shear) = (100.0, 40.0);
            super::flow(s, Yield { strength, shear })
        };
        assert!(flow([90.0, 0.0, 0.0, 0.0, 0.0, 0.0]).is_none());
        let (e, over) = flow([130.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        assert!((over - 0.3).abs() < 1e-12);
        // 30 MPa over three times the shear modulus, no change of volume.
        assert!((e[0] - 0.25).abs() < 1e-12 && (e[0] + e[1] + e[2]).abs() < 1e-12);
        let (e, _) = flow([0.0, 0.0, 0.0, 0.0, 0.0, 100.0]).unwrap();
        // The stress left is the shear strain times the modulus less.
        let left = 100.0 - 40.0 * e[5];
        assert!((left - 100.0 / 3f64.sqrt()).abs() < 1e-9);
    }
}
