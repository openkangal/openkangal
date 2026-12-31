// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of the meridian plane against the kernel's splines.

use super::*;

#[test]
fn a_polynomial_is_the_spline_the_kernel_has() {
    let m = Meridian::polynomial(9, |t| DVec2::new((2.0 * t).sin(), t.exp())).unwrap();
    let Meridian::Curve(c) = &m else {
        panic!("a line")
    };
    for k in 0..=20 {
        let t = f64::from(k) / 20.0;
        let (a, b): ([DVec2; 3], [DVec2; 3]) = (m.at(t), c.ders(t));
        for (a, b) in a.into_iter().zip(b) {
            assert!(a.distance(b) < 1e-9, "{t}: {a} {b}");
        }
    }
}
