// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field far away as the part that is wanted and the one that is not, and
//! how alike the signals of two antennas are.

use super::{directions, FarField, Pattern};
use crate::vector::{dot, J, NOTHING};
use crate::Z0;

/// Into which two parts a field is taken apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Split {
    /// Along a direction and across it, as an antenna range that turns a
    /// probe measures them: A. C. Ludwig, The definition of cross
    /// polarization, IEEE Trans. Antennas Propag. 21 (1973), the third one.
    /// The angle of the first from X, seen along Z.
    Directions(f64),
    /// Turning to the right and to the left, looking the way the wave goes.
    Turns,
}

impl FarField {
    /// W per steradian of both parts into the direction `theta`, `phi`.
    pub fn parts(&self, theta: f64, phi: f64, split: Split) -> [f64; 2] {
        let [ray, a, b] = directions(theta, phi);
        let e = self.at(ray);
        let (p, q) = (dot(a, e), dot(b, e));
        let both = match split {
            Split::Directions(from_x) => {
                let (sin, cos) = (phi - from_x).sin_cos();
                [p * cos - q * sin, p * sin + q * cos]
            }
            Split::Turns => {
                let half = std::f64::consts::FRAC_1_SQRT_2;
                [(p + J * q) * half, (p - J * q) * half]
            }
        };
        both.map(|v| v.norm_sqr() / (2.0 * Z0))
    }
}

/// How alike the signals of two antennas are when waves come evenly from
/// everywhere, 0 to 1: the square of the correlation of their fields
/// (R. G. Vaughan, J. B. Andersen 1987; S. Blanch, J. Romeu, I. Corbella,
/// Electronics Letters 39, 2003, for the same from scattering parameters).
/// Both on the directions of `grid`.
pub fn alike(a: &FarField, b: &FarField, grid: &Pattern) -> f64 {
    let rows = grid.theta.len() - 1;
    let step = std::f64::consts::PI / rows as f64;
    let (mut both, mut first, mut second) = (NOTHING, 0.0, 0.0);
    for theta in &grid.theta {
        let from = (theta - 0.5 * step).max(0.0);
        let to = (theta + 0.5 * step).min(std::f64::consts::PI);
        let area = from.cos() - to.cos();
        for phi in &grid.phi {
            let ray = directions(*theta, *phi)[0];
            let (e, f) = (a.at(ray), b.at(ray));
            for i in 0..3 {
                both += e[i] * f[i].conj() * area;
                first += area * e[i].norm_sqr();
                second += area * f[i].norm_sqr();
            }
        }
    }
    match first > 0.0 && second > 0.0 {
        true => both.norm_sqr() / (first * second),
        false => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dipole, far};
    use super::super::{pattern, Source};
    use super::*;
    use std::f64::consts::PI;

    /// Along X and, a quarter of a period later or earlier, along Y: round,
    /// one way seen from above, the other way from below.
    #[test]
    fn two_crossed_dipoles_a_quarter_apart_turn_the_field() {
        let mut other = dipole([0.0; 3], 1);
        other.electric = other.electric.map(|v| v * -J);
        let f = far(vec![dipole([0.0; 3], 0), other], Vec::new());
        let [right, left] = f.parts(0.0, 0.0, Split::Turns);
        assert!(right > 0.0 && left < 1e-12 * right, "{right} {left}");
        let [right, left] = f.parts(PI, 0.0, Split::Turns);
        assert!(left > 0.0 && right < 1e-12 * left);
        // The parts are all there is, and a direction has half of a round one.
        let [along, across] = f.parts(0.0, 0.4, Split::Directions(0.3));
        assert!((along / across - 1.0).abs() < 1e-9);
        let whole = f.intensity(directions(1.0, 0.7)[0]);
        for split in [Split::Turns, Split::Directions(0.2)] {
            let sum: f64 = f.parts(1.0, 0.7, split).iter().sum();
            assert!((sum / whole - 1.0).abs() < 1e-12);
        }
    }

    /// A dipole along X sends only along X in the planes of a range.
    #[test]
    fn a_dipole_has_nothing_across_in_its_planes() {
        let f = far(vec![dipole([0.0; 3], 0)], Vec::new());
        for phi in [0.0, 0.5 * PI] {
            let [along, across] = f.parts(0.8, phi, Split::Directions(0.0));
            assert!(across < 1e-20 * along.max(1e-9), "{along} {across}");
        }
    }

    #[test]
    fn signals_far_apart_or_across_have_nothing_in_common() {
        let of = |s: Source| far(vec![s], Vec::new());
        let one = of(dipole([0.0; 3], 2));
        let grid = pattern(&one, 60);
        assert!((alike(&one, &one, &grid) - 1.0).abs() < 1e-12);
        assert!(alike(&one, &of(dipole([0.0; 3], 0)), &grid) < 1e-9);
        // Several wave lengths of 314 mm.
        assert!(alike(&one, &of(dipole([2000.0, 0.0, 0.0], 2)), &grid) < 0.02);
        assert!(alike(&one, &of(dipole([20.0, 0.0, 0.0], 2)), &grid) > 0.9);
    }
}
