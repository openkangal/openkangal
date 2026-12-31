// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the walls of a channel take.

/// Darcy's friction factor for any Reynolds number and roughness over
/// diameter: S. W. Churchill, *Friction-factor equation spans all fluid-flow
/// regimes*, Chemical Engineering, 7 November 1977. Laminar flow in a slit
/// is 1.5 times that in a tube of the same hydraulic diameter: `laminar` is
/// 64 for a tube and 96 for a slit.
pub(crate) fn factor(reynolds: f64, roughness: f64, laminar: f64) -> f64 {
    let re = reynolds.max(1e-3);
    let slow = (laminar / 8.0 / re).powi(12);
    if re < 100.0 {
        return laminar / re;
    }
    let a = (2.457 * (1.0 / ((7.0 / re).powf(0.9) + 0.27 * roughness)).ln()).powi(16);
    let b = (37_530.0 / re).powi(16);
    // Churchill has (8/Re)^12 for the tube, whose factor is 64/Re = 8·8/Re.
    8.0 * (slow + (a + b).powf(-1.5)).powf(1.0 / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_has_the_known_limits() {
        assert!((factor(1000.0, 0.0, 64.0) / 0.064 - 1.0).abs() < 1e-3);
        assert!((factor(1000.0, 0.0, 96.0) / 0.096 - 1.0).abs() < 1e-3);
        // Colebrook: 0.02219 at Re 1e5, roughness 0.001; 0.01799 smooth.
        assert!((factor(1e5, 0.001, 64.0) / 0.0222 - 1.0).abs() < 0.02);
        assert!((factor(1e5, 0.0, 64.0) / 0.0180 - 1.0).abs() < 0.02);
        // No step where the short way ends.
        let step = factor(100.1, 0.01, 64.0) / factor(99.9, 0.01, 64.0);
        assert!((step - 1.0).abs() < 0.01);
    }
}
