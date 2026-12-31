// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where water boils: W. Wagner and A. Pruss, "International Equations for the Saturation
//! Properties of Ordinary Water Substance", J. Phys. Chem. Ref. Data 22 (1993), equation 1.

/// K and Pa at the critical point.
const CRITICAL: [f64; 2] = [647.096, 22.064e6];
/// The triple point, K.
const LOWEST: f64 = 273.16;

/// The pressure below which liquid water boils, Pa absolute, at `t` K; `None` where there is
/// no liquid water beside its vapour.
pub fn water_vapour_pressure(t: f64) -> Option<f64> {
    if !(LOWEST - 0.02..=CRITICAL[0]).contains(&t) {
        return None;
    }
    let v = 1.0 - t / CRITICAL[0];
    let sum = -7.859_517_83 * v + 1.844_082_59 * v.powf(1.5) - 11.786_649_7 * v.powi(3)
        + 22.680_741_1 * v.powf(3.5)
        - 15.961_871_9 * v.powi(4)
        + 1.801_225_02 * v.powf(7.5);
    Some(CRITICAL[1] * (CRITICAL[0] / t * sum).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 611.66 Pa at the triple point and one atmosphere at 99.97 °C.
    #[test]
    fn water_boils_where_it_does() {
        let at = |t: f64| water_vapour_pressure(t).unwrap();
        assert!((at(273.16) / 611.66 - 1.0).abs() < 1e-3);
        assert!((at(373.124) / 101_325.0 - 1.0).abs() < 1e-3);
        assert!(water_vapour_pressure(700.0).is_none());
    }
}
