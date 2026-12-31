// SPDX-License-Identifier: AGPL-3.0-or-later
//! What takes the energy out of the modes. All kinds add up.

use crate::ResponseError;
use std::f64::consts::TAU;

/// The damping of a structure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Damping {
    /// The same part of the critical damping for every mode, such as 0.02.
    pub ratio: f64,
    /// More of it for the single modes, from the first on; the modes after
    /// the list get none.
    pub per_mode: Vec<f64>,
    /// Rayleigh damping: `alpha` times the mass (1/s) and `beta` times the
    /// stiffness (s).
    pub rayleigh: [f64; 2],
    /// Structural damping: the loss factor of the material, the same at all
    /// frequencies. In time and by a spectrum it counts as the viscous
    /// damping that takes as much at resonance, half of it as a ratio.
    pub structural: f64,
}

impl Damping {
    /// The same ratio for all modes.
    pub fn of_ratio(ratio: f64) -> Damping {
        Damping {
            ratio,
            ..Damping::default()
        }
    }

    /// The Rayleigh damping that has the given ratios at two frequencies
    /// (Hz). Between them it is lower, outside higher.
    pub fn rayleigh_through(
        [(f1, z1), (f2, z2)]: [(f64, f64); 2],
    ) -> Result<Damping, ResponseError> {
        let (a, b) = (TAU * f1, TAU * f2);
        let beta = 2.0 * (b * z2 - a * z1) / (b * b - a * a);
        let alpha = 2.0 * a * z1 - beta * a * a;
        if !(a > 0.0 && b > 0.0 && alpha.is_finite() && beta.is_finite()) {
            return Err(ResponseError::BadValue(
                "a pair of frequencies that are not two different ones above zero",
            ));
        }
        if alpha < 0.0 || beta < 0.0 {
            return Err(ResponseError::BadValue(
                "a pair of damping ratios this far apart (they ask for a negative damping)",
            ));
        }
        Ok(Damping {
            rayleigh: [alpha, beta],
            ..Damping::default()
        })
    }

    /// The damping of a structure of several materials: every mode gets the
    /// ratios of the materials in the parts in which its strain energy lies
    /// (Raggett 1975; Johnson and Kienholz 1982). `ratios`: one per body;
    /// `energies`: for each mode the energy in every body, in any unit.
    pub fn by_material(ratios: &[f64], energies: &[Vec<f64>]) -> Result<Damping, ResponseError> {
        let of = |own: &Vec<f64>| {
            let whole: f64 = own.iter().sum();
            let sound = own.len() == ratios.len() && whole > 0.0 && own.iter().all(|e| *e >= 0.0);
            let taken: f64 = own.iter().zip(ratios).map(|(e, z)| e * z).sum();
            sound.then_some(taken / whole)
        };
        let per_mode: Option<Vec<f64>> = energies.iter().map(of).collect();
        let out = Damping {
            per_mode: per_mode.ok_or(ResponseError::BadValue("the energies of the modes"))?,
            ..Damping::default()
        };
        out.check()?;
        Ok(out)
    }

    /// The viscous ratio of mode `k` with the natural frequency `omega`,
    /// rad/s, without the structural part.
    pub(crate) fn viscous(&self, k: usize, omega: f64) -> f64 {
        // What moves freely is not damped: nothing it could be damped
        // against is known.
        if omega == 0.0 {
            return 0.0;
        }
        let [alpha, beta] = self.rayleigh;
        let own = self.per_mode.get(k).copied().unwrap_or(0.0);
        self.ratio + own + 0.5 * (alpha / omega + beta * omega)
    }

    pub(crate) fn check(&self) -> Result<(), ResponseError> {
        let more = [self.ratio, self.structural];
        let mut all = more.iter().chain(&self.rayleigh).chain(&self.per_mode);
        if all.all(|v| *v >= 0.0 && v.is_finite()) {
            Ok(())
        } else {
            Err(ResponseError::BadValue("the damping"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materials_count_by_their_energy() {
        let own = Damping::by_material(&[0.01, 0.05], &[vec![3.0, 1.0], vec![0.0, 2.0]]).unwrap();
        assert!((own.per_mode[0] - 0.02).abs() < 1e-15);
        assert!((own.per_mode[1] - 0.05).abs() < 1e-15);
        assert!(Damping::by_material(&[0.01], &[vec![1.0, 1.0]]).is_err());
        assert!(Damping::by_material(&[-0.01], &[vec![1.0]]).is_err());
    }
}
