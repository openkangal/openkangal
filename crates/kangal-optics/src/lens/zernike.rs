// SPDX-License-Identifier: AGPL-3.0-or-later
//! Zernike's functions over a round pupil, in the order and size of R. Noll,
//! J. Opt. Soc. Am. 66, 207 (1976): the mean square of each over the pupil is
//! 1, so the coefficients are the shares of the error of the wavefront.

/// The first fifteen, from number 1 on.
pub const NAMES: [&str; 15] = [
    "Mean",
    "Tilt across",
    "Tilt upright",
    "Defocus",
    "Astigmatism, slanted",
    "Astigmatism",
    "Coma, upright",
    "Coma, across",
    "Trefoil, upright",
    "Trefoil, across",
    "Spherical aberration",
    "Astigmatism, second",
    "Astigmatism, slanted, second",
    "Quatrefoil",
    "Quatrefoil, slanted",
];

/// The radial order n and the number m of waves around of function `j`.
fn order(j: usize) -> (i32, i32) {
    let mut n = 0;
    let mut left = j as i32 - 1;
    while left > n {
        n += 1;
        left -= n;
    }
    // Within a row m rises in pairs from the row's parity.
    let m = n % 2 + 2 * ((left + (n + 1) % 2) / 2);
    (n, m)
}

fn factorial(k: i32) -> f64 {
    (1..=k).map(f64::from).product()
}

/// Function `j` (from 1 on) at the place `(x, y)` of a pupil of radius 1.
/// The angle counts from x.
pub fn zernike(j: usize, [x, y]: [f64; 2]) -> f64 {
    let (n, m) = order(j);
    let r = x.hypot(y);
    let term = |s: i32| {
        let sign = if s % 2 == 0 { 1.0 } else { -1.0 };
        let below = factorial(s) * factorial((n + m) / 2 - s) * factorial((n - m) / 2 - s);
        sign * factorial(n - s) / below * r.powi(n - 2 * s)
    };
    let radial: f64 = (0..=(n - m) / 2).map(term).sum();
    let size = f64::from(n + 1).sqrt();
    if m == 0 {
        return size * radial;
    }
    let turn = f64::from(m) * y.atan2(x);
    let around = if j % 2 == 0 { turn.cos() } else { turn.sin() };
    std::f64::consts::SQRT_2 * size * radial * around
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lens::even_places;

    #[test]
    fn the_order_is_that_of_noll() {
        let table = [
            (0, 0),
            (1, 1),
            (1, 1),
            (2, 0),
            (2, 2),
            (2, 2),
            (3, 1),
            (3, 1),
            (3, 3),
            (3, 3),
            (4, 0),
            (4, 2),
            (4, 2),
            (4, 4),
            (4, 4),
        ];
        for (j, want) in table.into_iter().enumerate() {
            assert_eq!(order(j + 1), want, "{}", j + 1);
        }
    }

    #[test]
    fn they_are_square_to_each_other_and_of_size_one() {
        let places = even_places(24);
        let mean = |a: usize, b: usize| {
            let of = |p: &[f64; 2]| zernike(a, *p) * zernike(b, *p);
            places.iter().map(of).sum::<f64>() / places.len() as f64
        };
        for a in 1..=11 {
            for b in 1..=a {
                let want = if a == b { 1.0 } else { 0.0 };
                assert!((mean(a, b) - want).abs() < 0.01, "{a} {b} {}", mean(a, b));
            }
        }
    }

    #[test]
    fn defocus_and_spherical_aberration_have_their_shapes() {
        let p = [0.3, 0.4];
        assert!((zernike(4, p) - 3f64.sqrt() * (2.0 * 0.25 - 1.0)).abs() < 1e-14);
        let r2: f64 = 0.25;
        let want = 5f64.sqrt() * (6.0 * r2 * r2 - 6.0 * r2 + 1.0);
        assert!((zernike(11, p) - want).abs() < 1e-14);
        // Even numbers go with the cosine: 2 is the tilt along x.
        assert!((zernike(2, p) - 2.0 * 0.3).abs() < 1e-14);
        assert!((zernike(3, p) - 2.0 * 0.4).abs() < 1e-14);
    }
}
