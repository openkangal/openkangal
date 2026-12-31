// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values parts are sold in (the E series of IEC 60063).

/// From E24 on by its own table, which is older than the rule.
const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Series {
    Exact,
    E12,
    E24,
    /// 96 steps in a decade, on two digits after the point.
    E96,
}

impl Series {
    /// The value of the series that is nearest by ratio.
    pub(super) fn round(self, v: f64) -> f64 {
        if self == Series::Exact || !(v > 0.0 && v.is_finite()) {
            return v;
        }
        let decade = 10f64.powi(v.log10().floor() as i32);
        let steps: Vec<f64> = match self {
            Series::E12 => E12.to_vec(),
            Series::E24 => E24.to_vec(),
            _ => (0..96)
                .map(|i| (100.0 * 10f64.powf(i as f64 / 96.0)).round() / 100.0)
                .collect(),
        };
        let off = |s: &f64| (v / (decade * s)).ln().abs();
        let all = steps.into_iter().chain([10.0]);
        let best = all.min_by(|a, b| off(a).total_cmp(&off(b)));
        decade * best.unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_to_the_nearest_of_the_series() {
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-12, "{a} {b}");
        near(Series::E12.round(5.0e-12), 4.7e-12);
        near(Series::E24.round(5.0e-12), 5.1e-12);
        near(Series::E96.round(5.0e-12), 4.99e-12);
        near(Series::E12.round(9.7), 10.0);
        near(Series::Exact.round(9.7), 9.7);
    }
}
