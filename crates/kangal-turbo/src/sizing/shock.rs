// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loss of the shock between blades that meet the gas faster than sound: a shock square to
//! the flow at the mean of the Mach numbers in front and at the back of the blade it falls on
//! (Miller, Lewis, Hartmann 1961). Slanted shocks lose less; above 1.5 it is not to be trusted.

/// Rad: how far a gas has turned that went from the speed of sound to this Mach number.
fn turned(m: f64, g: f64) -> f64 {
    let wide = ((g + 1.0) / (g - 1.0)).sqrt();
    let root = (m * m - 1.0).max(0.0).sqrt();
    wide * (root / wide).atan() - root.atan()
}

/// The part of the total pressure that a shock square to the flow leaves.
fn left_by(m: f64, g: f64) -> f64 {
    let s = m * m;
    let first = (g + 1.0) * s / ((g - 1.0) * s + 2.0);
    let second = (g + 1.0) / (2.0 * g * s - g + 1.0);
    first.powf(g / (g - 1.0)) * second.powf(1.0 / (g - 1.0))
}

/// What the shock costs, over the total less the static pressure in front. `turning`: of the
/// back of the blade from its front edge to where the shock falls, rad.
pub fn shock_loss(mach: f64, turning: f64, g: f64) -> f64 {
    if mach <= 1.0 {
        return 0.0;
    }
    let aim = turned(mach, g) + turning.max(0.0);
    let (mut low, mut high) = (mach, 10.0);
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        if turned(middle, g) < aim {
            low = middle;
        } else {
            high = middle;
        }
    }
    let left = left_by(0.5 * (mach + low), g);
    let still = (1.0 + 0.5 * (g - 1.0) * mach * mach).powf(-g / (g - 1.0));
    (1.0 - left) / (1.0 - still)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shock_loses_what_was_worked_out_by_hand() {
        for (mach, turning, want) in [(1.2, 8.0f64, 0.0494), (1.4, 10.0, 0.13691)] {
            let loss = shock_loss(mach, turning.to_radians(), 1.4);
            assert!((loss - want).abs() < 2e-5, "{mach}: {loss}");
        }
        assert_eq!(shock_loss(0.99, 0.1, 1.4), 0.0);
        assert!((left_by(1.34411, 1.4) - 0.97097).abs() < 1e-5);
    }
}
