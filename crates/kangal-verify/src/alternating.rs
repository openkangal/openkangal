// SPDX-License-Identifier: AGPL-3.0-or-later
//! Problems of alternating currents, and the functions of their closed forms
//! (docs/design/verification.md). Lengths are in mm.

use crate::engine::unwatched;
use crate::magnetic::{MagneticField, MU_0};
use crate::{Run, VerifyError};
use kangal_analysis::electro::{
    compute_alternating, AlternatingCase, AlternatingExtra, AlternatingResult,
};
use std::f64::consts::TAU;

/// A number with a part in step and one a quarter of a turn ahead.
pub type Pair = [f64; 2];

pub fn times([a, b]: Pair, [c, d]: Pair) -> Pair {
    [a * c - b * d, a * d + b * c]
}

pub fn over([a, b]: Pair, [c, d]: Pair) -> Pair {
    let size = c * c + d * d;
    [(a * c + b * d) / size, (b * c - a * d) / size]
}

/// Bessel's functions of order 0 and 1 by their series, for `|z|` up to
/// about 10: the terms grow to `e^|z|` before they fall.
pub fn bessel(z: Pair) -> [Pair; 2] {
    let half = [0.5 * z[0], 0.5 * z[1]];
    let square = times(half, half);
    [([1.0, 0.0], 0.0), (half, 1.0)].map(|(first, order)| {
        let (mut term, mut sum): (Pair, Pair) = (first, first);
        for k in 1..60 {
            let k = f64::from(k);
            let next = times(term, square);
            term = next.map(|v| -v / (k * (k + order)));
            sum = [sum[0] + term[0], sum[1] + term[1]];
        }
        sum
    })
}

/// `k a` of round metal: `√(-j ω μ0 / ρ) a = (1 - j) a / δ`.
pub fn round(radius: f64, resistivity: f64, frequency: f64) -> Pair {
    let depth = (2.0 * resistivity / (TAU * frequency * MU_0)).sqrt();
    [radius / depth, -radius / depth]
}

/// The bodies and currents of `field`, all in step, at `frequency`.
pub fn swinging(field: MagneticField, frequency: f64) -> Result<AlternatingResult, VerifyError> {
    let field = field.into_case();
    let case = AlternatingCase {
        ahead: vec![0.0; field.sources.len()],
        wires: vec![None; field.sources.len()],
        steady: vec![0.0; field.sources.len()],
        field,
        frequency,
        still: Vec::new(),
        over: Vec::new(),
        extra: AlternatingExtra::default(),
    };
    Ok(unwatched(|w| compute_alternating(&case, w))?)
}

pub fn run_of(r: &AlternatingResult, values: Vec<f64>) -> Run {
    Run {
        elements: r.elements,
        nodes: r.mesh_nodes,
        values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// J0 and J1 of 1, and J0 of 1 - j.
    #[test]
    fn the_series_give_the_functions_of_the_tables() {
        let [zero, one] = bessel([1.0, 0.0]);
        assert!((zero[0] - 0.765_197_686_557_967).abs() < 1e-14 && zero[1] == 0.0);
        assert!((one[0] - 0.440_050_585_744_934).abs() < 1e-14 && one[1] == 0.0);
        let [zero, _] = bessel([1.0, -1.0]);
        assert!((zero[0] - 0.937_608_476_806_029).abs() < 1e-12, "{zero:?}");
        assert!((zero[1] - 0.496_529_947_609_141).abs() < 1e-12, "{zero:?}");
    }

    #[test]
    fn a_quotient_undoes_a_product() {
        let [a, b] = [[1.5, -2.0], [0.25, 3.0]];
        let back = over(times(a, b), b);
        assert!((back[0] - a[0]).abs() < 1e-14 && (back[1] - a[1]).abs() < 1e-14);
    }
}
