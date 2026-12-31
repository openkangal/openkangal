// SPDX-License-Identifier: AGPL-3.0-or-later
//! The principal stresses of a stress tensor
//! (docs/design/analysis-document.md, "Results").

/// The principal stresses of `s` (xx, yy, zz, yz, xz, xy), the largest
/// first: the roots of the characteristic polynomial in their
/// trigonometric form.
pub fn principal(s: &[f64; 6]) -> [f64; 3] {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    let d = [s[0] - mean, s[1] - mean, s[2] - mean];
    let shear = s[3] * s[3] + s[4] * s[4] + s[5] * s[5];
    // The second and third invariants of the deviator.
    let j2 = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) / 2.0 + shear;
    if j2 <= 0.0 {
        return [mean; 3];
    }
    let j3 = d[0] * d[1] * d[2] + 2.0 * s[3] * s[4] * s[5]
        - d[0] * s[3] * s[3]
        - d[1] * s[4] * s[4]
        - d[2] * s[5] * s[5];
    let radius = 2.0 * (j2 / 3.0).sqrt();
    let cosine = (3.0 * 3f64.sqrt() / 2.0 * j3 / j2.powf(1.5)).clamp(-1.0, 1.0);
    let angle = cosine.acos() / 3.0;
    let third = std::f64::consts::TAU / 3.0;
    [angle, angle - third, angle + third].map(|a| mean + radius * a.cos())
}

pub fn von_mises(s: &[f64; 6]) -> f64 {
    let normal = (s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2);
    let shear = s[3] * s[3] + s[4] * s[4] + s[5] * s[5];
    (normal / 2.0 + 3.0 * shear).sqrt()
}

#[cfg(test)]
mod tests {
    use super::principal;

    fn near(got: [f64; 3], want: [f64; 3]) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-9 * w.abs().max(1.0), "{got:?} {want:?}");
        }
    }

    #[test]
    fn the_principal_stresses_come_largest_first() {
        near(principal(&[0.0; 6]), [0.0; 3]);
        near(principal(&[5.0, 5.0, 5.0, 0.0, 0.0, 0.0]), [5.0; 3]);
        near(
            principal(&[-3.0, 7.0, 1.0, 0.0, 0.0, 0.0]),
            [7.0, 1.0, -3.0],
        );
        // Pure shear in each plane.
        for i in 3..6 {
            let mut s = [0.0; 6];
            s[i] = 4.0;
            near(principal(&s), [4.0, 0.0, -4.0]);
        }
        // Plane stress, Mohr's circle: centre 30, radius 50.
        near(
            principal(&[60.0, 0.0, 0.0, 0.0, 0.0, 40.0]),
            [80.0, 0.0, -20.0],
        );
    }

    #[test]
    fn the_sum_and_the_sum_of_squares_are_kept() {
        let s = [12.0, -7.5, 3.25, 8.0, -2.0, 5.5];
        let p = principal(&s);
        assert!(p[0] >= p[1] && p[1] >= p[2]);
        let trace = s[0] + s[1] + s[2];
        assert!((p.iter().sum::<f64>() - trace).abs() < 1e-9);
        let squares = s[..3].iter().map(|v| v * v).sum::<f64>()
            + 2.0 * s[3..].iter().map(|v| v * v).sum::<f64>();
        assert!((p.iter().map(|v| v * v).sum::<f64>() - squares).abs() < 1e-8);
    }
}
