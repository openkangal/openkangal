// SPDX-License-Identifier: AGPL-3.0-or-later
//! Integration points of the triangle and of a line.

/// Points and weights of the four-point Gauss rule from 0 to 1, exact to
/// degree 7.
fn gauss4() -> [(f64, f64); 4] {
    let inner = (3.0 / 7.0 - 2.0 / 7.0 * 1.2f64.sqrt()).sqrt();
    let outer = (3.0 / 7.0 + 2.0 / 7.0 * 1.2f64.sqrt()).sqrt();
    let (heavy, light) = ((18.0 + 30f64.sqrt()) / 72.0, (18.0 - 30f64.sqrt()) / 72.0);
    [
        (0.5 - 0.5 * outer, light),
        (0.5 - 0.5 * inner, heavy),
        (0.5 + 0.5 * inner, heavy),
        (0.5 + 0.5 * outer, light),
    ]
}

/// `(u, v, weight)` on the triangle 0 <= u, v and u + v <= 1; the weights sum
/// to its area of a half. Exact to degree 6: a parabolic stress times a
/// parabolic arm times the area of a parabolic face.
pub(crate) fn triangle_points() -> impl Iterator<Item = (f64, f64, f64)> {
    gauss4().into_iter().flat_map(|(u, wu)| {
        gauss4()
            .into_iter()
            .map(move |(v, wv)| (u, v * (1.0 - u), wu * wv * (1.0 - u)))
    })
}

/// `(t, weight)` from 0 to 1 over equal parts with four points each.
pub(crate) fn line_points(parts: usize) -> impl Iterator<Item = (f64, f64)> {
    let width = 1.0 / parts as f64;
    (0..parts).flat_map(move |i| {
        gauss4()
            .into_iter()
            .map(move |(t, w)| ((i as f64 + t) * width, w * width))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangle_rule_is_exact_to_degree_six() {
        let factorial = |n: i32| (1..=n).map(f64::from).product::<f64>();
        for p in 0..=6 {
            for q in 0..=6 - p {
                let sum: f64 = triangle_points()
                    .map(|(u, v, w)| w * u.powi(p) * v.powi(q))
                    .sum();
                let exact = factorial(p) * factorial(q) / factorial(p + q + 2);
                assert!((sum - exact).abs() < 1e-15, "{p} {q}");
            }
        }
    }

    #[test]
    fn line_rule_is_exact_to_degree_seven() {
        let sum: f64 = line_points(3).map(|(t, w)| w * t.powi(7)).sum();
        assert!((sum - 0.125).abs() < 1e-15);
    }
}
