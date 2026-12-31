// SPDX-License-Identifier: AGPL-3.0-or-later
//! Principal stresses (docs/design/analysis-document.md, "Results").

use crate::symmetric::eigenvalues;

/// The principal stresses of a tensor `xx, yy, zz, yz, xz, xy` (the order of
/// [`crate::StaticResult::stress`]), from the largest to the smallest:
/// positive is tension.
pub fn principal_stresses(s: &[f64; 6]) -> [f64; 3] {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let mut out = eigenvalues([[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]]);
    out.sort_by(|a, b| b.total_cmp(a));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(s: [f64; 6], want: [f64; 3]) {
        let got = principal_stresses(&s);
        let size = s.iter().fold(1e-300, |m: f64, x| m.max(x.abs()));
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-12 * size, "{s:?}: {got:?}, not {want:?}");
        }
    }

    #[test]
    fn known_states() {
        near([0.0; 6], [0.0; 3]);
        // Tension, sorted from any axis; shear; both in one plane.
        near([-5.0, 0.0, 30.0, 0.0, 0.0, 0.0], [30.0, 0.0, -5.0]);
        near([0.0, 0.0, 0.0, 0.0, 0.0, 7.0], [7.0, 0.0, -7.0]);
        near([0.0, 0.0, 0.0, -7.0, 0.0, 0.0], [7.0, 0.0, -7.0]);
        near([50.0, 10.0, 0.0, 0.0, 0.0, 15.0], [55.0, 5.0, 0.0]);
        near([50.0, 0.0, 10.0, 0.0, 15.0, 0.0], [55.0, 5.0, 0.0]);
    }

    #[test]
    fn equal_roots() {
        near([-3.0, -3.0, -3.0, 0.0, 0.0, 0.0], [-3.0; 3]);
        // 1 + the all-ones matrix: 4, 1, 1; and its negative.
        near([2.0, 2.0, 2.0, 1.0, 1.0, 1.0], [4.0, 1.0, 1.0]);
        near([-2.0, -2.0, -2.0, -1.0, -1.0, -1.0], [-1.0, -1.0, -4.0]);
        // A hair off equal, at any scale.
        near([2e9, 2e9, 2e9, 1e9, 1e9, 1e9 + 1e-3], [4e9, 1e9, 1e9]);
        near([1.0, 1.0, 1.0, 1e-200, 0.0, 0.0], [1.0; 3]);
    }

    /// The invariants, and von Mises from both sides.
    #[test]
    fn a_general_state_keeps_its_invariants() {
        let s = [12.0, -7.0, 3.5, 4.0, -9.0, 6.0];
        let p = principal_stresses(&s);
        assert!(p[0] > p[1] && p[1] > p[2]);
        assert!((p.iter().sum::<f64>() - 8.5).abs() < 1e-12);
        let det = 12.0 * (-7.0 * 3.5 - 16.0) - 6.0 * (6.0 * 3.5 + 36.0) - 9.0 * (24.0 - 63.0);
        assert!((p[0] * p[1] * p[2] - det).abs() < 1e-10);
        let vm = kangal_fe::von_mises(&[p[0], p[1], p[2], 0.0, 0.0, 0.0]);
        assert!((vm - kangal_fe::von_mises(&s)).abs() < 1e-12);
    }
}
