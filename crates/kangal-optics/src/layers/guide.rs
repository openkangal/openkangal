// SPDX-License-Identifier: AGPL-3.0-or-later
//! The waves flat layers carry along: those that die out on both sides
//! (P. Yeh, Optical Waves in Layered Media, 11; the condition is written
//! out in docs/design/light-waves.md).

use super::{admits, leaning, roots::zeros, Swing};
use crate::error::OpticsError;
use crate::surface::Film;
use kangal_response::Complex;
use std::f64::consts::TAU;

const STEPS: usize = 4000;
/// Above this many times e a field is beyond what can be told from zero.
const STEEPEST: f64 = 300.0;

/// The index each wave feels, the largest first. `ends`: the indices of the
/// media below and above the layers. Losses of the layers do not count.
pub fn guided(
    films: &[Film],
    ends: [f64; 2],
    nm: f64,
    swing: Swing,
) -> Result<Vec<f64>, OpticsError> {
    let films: Vec<&Film> = films.iter().filter(|f| f.thick > 0.0).collect();
    let least = ends[0].max(ends[1]);
    let most = films
        .iter()
        .map(|f| f.index)
        .fold(f64::NEG_INFINITY, f64::max);
    if !(nm > 0.0) {
        return Err(OpticsError::Value("the wavelength"));
    }
    if most <= least {
        // Nothing holds the light.
        return Ok(Vec::new());
    }
    let fades = films
        .iter()
        .map(|f| (most * most - f.index * f.index).max(0.0).sqrt() * f.thick);
    let steep = fades.sum::<f64>() * TAU / nm;
    if steep > STEEPEST {
        return Err(OpticsError::Value(
            "the thickness of the layers, too many wavelengths for waves that guide,",
        ));
    }
    // The field at the lower face carried up; zero: it dies out above too.
    let left = |index: f64| {
        let ends = ends.map(|n| admits(Complex::from(n), index, swing));
        let mut all = [[Complex::ONE, Complex::ZERO], [Complex::ZERO, Complex::ONE]];
        for f in &films {
            let n = Complex::from(f.index);
            let own = admits(n, index, swing);
            let turn = Complex::I * leaning(n, index) * (TAU * f.thick / nm);
            let (up, down) = (turn.exp(), (-turn).exp());
            let cos = (up + down) * 0.5;
            // -i·sin.
            let sin = (down - up) * 0.5;
            let layer = [[cos, sin / own], [sin * own, cos]];
            let entry = |i: usize, k: usize| all[i][0] * layer[0][k] + all[i][1] * layer[1][k];
            all = [[entry(0, 0), entry(0, 1)], [entry(1, 0), entry(1, 1)]];
        }
        let [a, b] = ends;
        (a * all[0][0] + a * b * all[0][1] + all[1][0] + b * all[1][1]).im
    };
    let edge = 1e-9 * (most - least).max(1e-3);
    let mut out = zeros(&left, [least + edge, most - edge], STEPS);
    out.reverse();
    Ok(out)
}

/// After this way, mm, all light has gone over from one of two like guides
/// to the other: `L/(2·(N1 - N2))` of the first two waves.
pub fn crossing(waves: &[f64], nm: f64) -> Option<f64> {
    match waves {
        [a, b, ..] if a > b => Some(0.5e-6 * nm / (a - b)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(index: f64, thick: f64) -> Film {
        Film {
            index,
            loss: 0.0,
            thick,
        }
    }

    fn near(found: &[f64], want: &[f64], within: f64) {
        assert_eq!(found.len(), want.len(), "{found:?}");
        for (a, b) in found.iter().zip(want) {
            assert!((a - b).abs() < within, "{found:?} {want:?}");
        }
    }

    #[test]
    fn a_layer_carries_the_waves_of_its_closed_form() {
        let layer = [film(1.5, 2000.0)];
        let of = |swing| guided(&layer, [1.45; 2], 1000.0, swing).unwrap();
        let across = of(Swing::Across);
        near(&across, &[1.489_780_61, 1.462_569_50], 1e-7);
        near(&of(Swing::Within), &[1.489_430_34, 1.461_990_19], 1e-7);
        // The even one: u·tan u = w.
        let n = across[0];
        let u = TAU * (1.5f64.powi(2) - n * n).sqrt();
        let w = TAU * (n * n - 1.45f64.powi(2)).sqrt();
        assert!((u * u.tan() - w).abs() < 1e-6);
    }

    #[test]
    fn a_thin_layer_of_a_large_step_has_one_wave_of_each_kind() {
        let layer = [film(3.48, 220.0)];
        let of = |swing| guided(&layer, [1.444; 2], 1550.0, swing).unwrap();
        near(&of(Swing::Across), &[2.851_738_99], 1e-7);
        near(&of(Swing::Within), &[2.056_288_33], 1e-7);
    }

    #[test]
    fn light_goes_over_between_two_layers() {
        let pair = [film(1.5, 2000.0), film(1.45, 1000.0), film(1.5, 2000.0)];
        let waves = guided(&pair, [1.45; 2], 1000.0, Swing::Across).unwrap();
        near(&waves[..2], &[1.490_392_35, 1.489_188_68], 1e-7);
        // 415.396 waves of 1 µm.
        let far = crossing(&waves, 1000.0).unwrap();
        assert!((far / 0.415_396 - 1.0).abs() < 1e-4, "{far}");
    }

    #[test]
    fn without_a_layer_that_holds_it_no_light_is_guided() {
        let layer = [film(1.4, 2000.0)];
        let found = guided(&layer, [1.45, 1.0], 1000.0, Swing::Across).unwrap();
        assert!(found.is_empty() && crossing(&found, 1000.0).is_none());
        let thick = [film(1.5, 2e6), film(1.0, 1e6)];
        assert!(guided(&thick, [1.0; 2], 1000.0, Swing::Across).is_err());
    }
}
