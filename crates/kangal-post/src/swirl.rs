// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a fluid turns: measures of a vortex from how the velocity changes
//! from place to place. A plain shear flow turns nowhere by any but the
//! vorticity, and that is right.

use glam::{DMat3, DVec3};

use crate::field::Shear;
use crate::tensor::{components, principal};

/// What the slopes of a velocity say of the turning at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swirl {
    /// Twice the turning of the fluid as a rigid body, 1/s.
    pub vorticity: DVec3,
    /// Half of what turning is ahead of stretching, 1/s² (Hunt, Wray and
    /// Moin). Above 0 the fluid turns.
    pub q: f64,
    /// The middle principal value of S² + W², 1/s² (Jeong and Hussain).
    /// Below 0 lies a vortex.
    pub lambda2: f64,
    /// How fast the streamlines go round, 1/s; 0 where they do not.
    pub turning: f64,
}

impl Swirl {
    /// From `slopes`, whose row i holds the changes of component i of the
    /// velocity along x, y and z. In a gas that is pressed together
    /// (`compressible`) the even growth is taken out of the stretching first.
    pub fn of(slopes: [[f64; 3]; 3], compressible: bool) -> Swirl {
        // Rows become columns of what glam holds, so it is turned over.
        let j = DMat3::from_cols_array_2d(&slopes).transpose();
        let turned = j.transpose();
        let mut stretch = (j + turned) * 0.5;
        let spin = (j - turned) * 0.5;
        if compressible {
            let mean = (stretch.x_axis.x + stretch.y_axis.y + stretch.z_axis.z) / 3.0;
            stretch -= DMat3::from_diagonal(DVec3::splat(mean));
        }
        let size = |m: &DMat3| m.to_cols_array().iter().map(|v| v * v).sum::<f64>();
        let sum = stretch * stretch + spin * spin;
        let middle = principal(&components(&sum, Shear::Tensor), Shear::Tensor);
        Swirl {
            vorticity: DVec3::new(
                slopes[2][1] - slopes[1][2],
                slopes[0][2] - slopes[2][0],
                slopes[1][0] - slopes[0][1],
            ),
            q: 0.5 * (size(&spin) - size(&stretch)),
            lambda2: middle.values[1],
            turning: turning(&j),
        }
    }

    /// The value of `q` a surface round the vortices of a flow is first drawn
    /// at: its `fastest` speed over its `size`, squared.
    pub fn proposed_level(fastest: f64, size: f64) -> f64 {
        (fastest / size).powi(2)
    }
}

/// The imaginary part of the eigenvalues of `j`, 0 when all are real.
fn turning(j: &DMat3) -> f64 {
    // x³ + a x² + b x + c, moved so that the square falls out: t³ + p t + r.
    let m = |row: usize, col: usize| j.col(col)[row];
    let trace = m(0, 0) + m(1, 1) + m(2, 2);
    let minors = m(0, 0) * m(1, 1) - m(0, 1) * m(1, 0) + m(0, 0) * m(2, 2) - m(0, 2) * m(2, 0)
        + m(1, 1) * m(2, 2)
        - m(1, 2) * m(2, 1);
    let third = trace / 3.0;
    let p = minors - trace * third;
    let r = -2.0 * third.powi(3) + third * minors - j.determinant();
    let under = (r / 2.0).powi(2) + (p / 3.0).powi(3);
    // Rounding of three equal real ones is not a turning.
    let size = j
        .to_cols_array()
        .iter()
        .fold(0.0_f64, |s, v| s.max(v.abs()));
    if under <= 1e-14 * size.powi(6) {
        return 0.0;
    }
    let root = under.sqrt();
    // The larger of the two first, then the other from their product.
    let big = if r > 0.0 {
        -r / 2.0 - root
    } else {
        -r / 2.0 + root
    };
    let u = big.cbrt();
    let v = if u == 0.0 { 0.0 } else { -p / (3.0 * u) };
    0.75_f64.sqrt() * (u - v).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
    }

    const STRENGTH: f64 = 1.0;
    const PULL: f64 = 2.0;
    const THICK: f64 = 0.01;

    /// The slopes in a vortex stretched along its axis (Burgers), at `x` beside
    /// it: known in closed form.
    fn stretched(x: f64) -> [[f64; 3]; 3] {
        let k = STRENGTH / std::f64::consts::TAU;
        let a = PULL / (4.0 * THICK);
        let e = (-a * x * x).exp();
        // Speed round the axis over the distance, and its slope outwards.
        let (over, slope) = match x == 0.0 {
            true => (k * a, k * a),
            false => {
                let over = k * (1.0 - e) / (x * x);
                (over, 2.0 * k * a * e - over)
            }
        };
        let inwards = -PULL / 2.0;
        [
            [inwards, -over, 0.0],
            [slope, inwards, 0.0],
            [0.0, 0.0, PULL],
        ]
    }

    #[test]
    fn a_stretched_vortex_has_its_known_values_on_the_axis() {
        let s = Swirl::of(stretched(0.0), false);
        close(s.vorticity.z, 15.915_494_3);
        close(s.q, 60.325_739_8);
        close(s.lambda2, -62.325_739_8);
        close(s.turning, 7.957_747_2);
        assert_eq!((s.vorticity.x, s.vorticity.y), (0.0, 0.0));
    }

    /// Where a measure changes its sign, in the thickness of the vortex.
    fn border(sign: impl Fn(Swirl) -> bool) -> f64 {
        let unit = (THICK / PULL).sqrt();
        let (mut a, mut b) = (1.0, 3.0);
        for _ in 0..60 {
            let m = 0.5 * (a + b);
            match sign(Swirl::of(stretched(m * unit), false)) {
                true => a = m,
                false => b = m,
            }
        }
        a
    }

    #[test]
    fn its_borders_lie_where_the_formulas_have_them() {
        assert!((border(|s| s.q > 0.0) - 2.058_14).abs() < 1e-4);
        assert!((border(|s| s.lambda2 < 0.0) - 1.954_04).abs() < 1e-4);
        assert!((border(|s| s.turning > 1e-3) - 2.241_81).abs() < 1e-4);
    }

    #[test]
    fn a_plain_shear_is_no_vortex() {
        let s = Swirl::of([[0.0, 5.0, 0.0], [0.0; 3], [0.0; 3]], false);
        close(s.q, 0.0);
        close(s.lambda2, 0.0);
        assert_eq!(s.turning, 0.0);
        close(s.vorticity.z, -5.0);
        // Even growth is no stretching in a gas.
        let grown = Swirl::of([[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]], true);
        close(grown.q, 0.0);
    }

    #[test]
    fn a_level_is_proposed_from_speed_and_size() {
        close(Swirl::proposed_level(10.0, 0.5), 400.0);
    }
}
