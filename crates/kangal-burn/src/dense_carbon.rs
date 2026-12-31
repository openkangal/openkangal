// SPDX-License-Identifier: AGPL-3.0-or-later
//! Carbon dioxide by a law of 42 terms, as good as it was measured: what shorter laws are held
//! against (R. Span, W. Wagner, *J. Phys. Chem. Ref. Data* 25, 1996).

use crate::pressed::CARBON_DIOXIDE;

/// kg/m³ at the critical point.
const DENSE: f64 = 10_624.906_3 * 0.044_009_8;

/// The part of each term, the powers of the density and of the inverse temperature, and the
/// power of the density in the exponent; 0: none.
#[rustfmt::skip]
const POWERS: [(f64, i32, f64, i32); 34] = [
    (0.388568232032, 1, 0.0, 0), (2.93854759427, 1, 0.75, 0), (-5.5867188535, 1, 1.0, 0),
    (-0.767531995925, 1, 2.0, 0), (0.317290055804, 2, 0.75, 0), (0.548033158978, 2, 2.0, 0),
    (0.122794112203, 3, 0.75, 0), (2.16589615432, 1, 1.5, 1), (1.58417351097, 2, 1.5, 1),
    (-0.231327054055, 4, 2.5, 1), (0.0581169164314, 5, 0.0, 1), (-0.553691372054, 5, 1.5, 1),
    (0.489466159094, 5, 2.0, 1), (-0.0242757398435, 6, 0.0, 1), (0.0624947905017, 6, 1.0, 1),
    (-0.121758602252, 6, 2.0, 1), (-0.370556852701, 1, 3.0, 2), (-0.0167758797004, 1, 6.0, 2),
    (-0.11960736638, 4, 3.0, 2), (-0.0456193625088, 4, 6.0, 2), (0.0356127892703, 4, 8.0, 2),
    (-0.00744277271321, 7, 6.0, 2), (-0.00173957049024, 8, 0.0, 2), (-0.0218101212895, 2, 7.0, 3),
    (0.0243321665592, 3, 12.0, 3), (-0.0374401334235, 3, 16.0, 3), (0.143387157569, 5, 22.0, 4),
    (-0.134919690833, 5, 24.0, 4), (-0.0231512250535, 6, 16.0, 4), (0.0123631254929, 7, 24.0, 4),
    (0.00210583219729, 8, 8.0, 4), (-0.000339585190264, 10, 2.0, 4),
    (0.00559936517716, 4, 28.0, 5), (-0.000303351180556, 8, 14.0, 6),
];

/// The part, both powers, how narrow the hill is along the density and along the inverse
/// temperature, and where along the latter it stands.
const HILLS: [(f64, i32, i32, [f64; 3]); 5] = [
    (-213.654886883, 2, 1, [25.0, 325.0, 1.16]),
    (26641.5691493, 2, 0, [25.0, 300.0, 1.19]),
    (-24027.2122046, 2, 1, [25.0, 300.0, 1.19]),
    (-283.41603424, 3, 3, [15.0, 275.0, 1.25]),
    (212.472844002, 3, 3, [20.0, 275.0, 1.22]),
];

/// Beside the critical point alone: the part, the powers of the distance, its share, and how
/// narrow it is along the density.
const POINTS: [(f64, [f64; 2], f64, f64); 3] = [
    (-0.666422765408, [3.5, 0.875], 0.3, 10.0),
    (0.726086323499, [3.5, 0.925], 0.3, 10.0),
    (0.0550686686128, [3.0, 0.875], 1.0, 12.5),
];
const POINTED: f64 = 0.7;
const ROUND: f64 = 0.3;
const NARROW: f64 = 275.0;

/// How the free energy beside that of the thin gas grows with the density, both as bare numbers.
fn grows(d: f64, t: f64) -> f64 {
    let powers = POWERS.iter().map(|(n, i, j, l)| {
        let own = n * d.powi(i - 1) * t.powf(*j);
        match l {
            0 => own * f64::from(*i),
            l => own * (-d.powi(*l)).exp() * (f64::from(*i) - f64::from(*l) * d.powi(*l)),
        }
    });
    let hills = HILLS.iter().map(|(n, i, j, [along, warm, at])| {
        let hill = (-along * (d - 1.0).powi(2) - warm * (t - at).powi(2)).exp();
        n * d.powi(*i) * t.powi(*j) * hill * (f64::from(*i) / d - 2.0 * along * (d - 1.0))
    });
    let off = (d - 1.0) * (d - 1.0);
    let points = POINTS.iter().map(|(n, [a, b], share, narrow)| {
        let theta = 1.0 - t + POINTED * off.powf(0.5 / ROUND);
        let far = theta * theta + share * off.powf(*a);
        if far <= 1e-300 {
            return 0.0;
        }
        let psi = (-narrow * off - NARROW * (t - 1.0).powi(2)).exp();
        let turns = (d - 1.0)
            * (POINTED * theta * 2.0 / ROUND * off.powf(0.5 / ROUND - 1.0)
                + 2.0 * share * a * off.powf(a - 1.0));
        let by_far = b * far.powf(b - 1.0) * turns;
        n * (far.powf(*b) * psi * (1.0 - 2.0 * narrow * (d - 1.0) * d) + by_far * d * psi)
    });
    powers.sum::<f64>() + hills.sum::<f64>() + points.sum::<f64>()
}

/// Pa, at K and kg/m³.
pub fn carbon_dioxide_pressure(t: f64, density: f64) -> f64 {
    let [warm, _, _, r] = CARBON_DIOXIDE;
    let d = density / DENSE;
    density * r * t * (1.0 + d * grows(d, warm / t))
}

/// kg/m³ of the gas at K and Pa, looked for from `begin`, what another law says. `None` when
/// none is found near it.
pub fn carbon_dioxide_density(t: f64, p: f64, begin: f64) -> Option<f64> {
    let mut found = begin;
    for _ in 0..50 {
        let d = 1e-6 * found;
        let slope = (carbon_dioxide_pressure(t, found + d) - carbon_dioxide_pressure(t, found - d))
            / (2.0 * d);
        let step = (p - carbon_dioxide_pressure(t, found)) / slope;
        if !(slope > 0.0 && step.is_finite()) {
            return None;
        }
        found += step.clamp(-0.3 * found, 0.3 * found);
        if step.abs() < 1e-10 * found {
            return ((found / begin - 1.0).abs() < 0.5).then_some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The critical pressure comes out of the numbers: one wrong digit, or a hill turned
    /// round, and it does not.
    #[test]
    fn the_critical_point_is_met() {
        let [t, p, ..] = CARBON_DIOXIDE;
        assert!((carbon_dioxide_pressure(t, DENSE) / p - 1.0).abs() < 1e-4);
    }

    #[test]
    fn densities_of_the_long_law() {
        for (t, p, density) in [
            (300.0, 1e5, 1.773_03),
            (300.0, 5e6, 128.398_28),
            (350.0, 1e7, 228.804_35),
            (500.0, 2e7, 235.243_69),
        ] {
            let found = carbon_dioxide_density(t, p, 1.02 * density).unwrap();
            assert!((found / density - 1.0).abs() < 3e-6, "{t} {p}: {found}");
        }
    }
}
