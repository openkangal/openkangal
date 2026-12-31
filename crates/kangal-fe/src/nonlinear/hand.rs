// SPDX-License-Identifier: AGPL-3.0-or-later
//! Simple formulas to check a nonlinear result by hand. Each names its source
//! and what it assumes. Design: `docs/design/nonlinear.md`, "Hand
//! calculation".

use std::f64::consts::PI;

/// The moment at which a rectangular section (width `b`, height `h` in the
/// plane of bending) starts to yield, `s b h² / 6`.
///
/// Source: elementary bending theory.
pub fn yield_moment(b: f64, h: f64, stress: f64) -> f64 {
    stress * b * h * h / 6.0
}

/// The moment a rectangular section carries when it yields all through,
/// `s b h² / 4`: 1.5 times [`yield_moment`]. Ideally plastic.
///
/// Source: plastic hinge theory (Prager and Hodge, Theory of Perfectly
/// Plastic Solids, 1951).
pub fn plastic_moment(b: f64, h: f64, stress: f64) -> f64 {
    stress * b * h * h / 4.0
}

/// The same for a round bar of diameter `d`, `s d³ / 6`.
///
/// Source: as [`plastic_moment`].
pub fn plastic_moment_round(d: f64, stress: f64) -> f64 {
    stress * d.powi(3) / 6.0
}

/// The torque a round bar of diameter `d` carries when it yields all through,
/// `pi d³ s / (12 sqrt 3)`. Ideally plastic after von Mises.
///
/// Source: Nádai, Theory of Flow and Fracture of Solids, 1950.
pub fn plastic_torque(d: f64, stress: f64) -> f64 {
    PI * d.powi(3) * stress / (12.0 * 3f64.sqrt())
}

/// The inner pressure that makes a long tube held along its axis (radii
/// `inner` and `outer`) yield all through, `2 s / sqrt 3 ln(b / a)`. Ideally
/// plastic after von Mises.
///
/// Source: Hill, The Mathematical Theory of Plasticity, 1950.
pub fn tube_limit_pressure(inner: f64, outer: f64, stress: f64) -> f64 {
    tube_pressure(inner, outer, outer, stress)
}

/// The inner pressure at which plastic flow in the same tube has come to the
/// radius `front`: `s / sqrt 3 (2 ln(c / a) + 1 - c² / b²)`. With `front`
/// equal to `inner` it is the pressure at which the bore starts to yield.
/// Exact for a material that keeps its volume, very close for metals.
///
/// Source: Hill, as [`tube_limit_pressure`].
pub fn tube_pressure(inner: f64, outer: f64, front: f64, stress: f64) -> f64 {
    stress / 3f64.sqrt() * (2.0 * (front / inner).ln() + 1.0 - (front / outer).powi(2))
}

/// The inner pressure at which a thick ball (radii `inner` and `outer`)
/// yields all through, `2 s ln(b / a)`. Ideally plastic.
///
/// Source: Hill, as [`tube_limit_pressure`].
pub fn ball_limit_pressure(inner: f64, outer: f64, stress: f64) -> f64 {
    2.0 * stress * (outer / inner).ln()
}

/// The pull at which a plate of `width` and `thickness` with a hole of
/// diameter `hole` in its middle yields across, `s t (w - d)`: thin plate,
/// ideally plastic.
///
/// Source: limit analysis, plane stress (Hodge, Plastic Analysis of
/// Structures, 1959).
pub fn holed_plate_limit(width: f64, hole: f64, thickness: f64, stress: f64) -> f64 {
    stress * thickness * (width - hole)
}

/// The pulling stress (force over the first area) of rubber drawn to
/// `stretch` times its length, sides free, volume kept:
/// `2 (l - 1 / l²) (c10 + c01 / l)`.
///
/// Source: Mooney 1940, Rivlin 1948.
pub fn rubber_pull(c10: f64, c01: f64, stretch: f64) -> f64 {
    2.0 * (stretch - stretch.powi(-2)) * (c10 + c01 / stretch)
}

/// Where the end of a thin cantilever goes under a force `f` that keeps its
/// direction square to the unloaded beam; `length`, bending stiffness `ei`.
/// Along the beam towards the clamp, then the way of the force. The beam
/// keeps its length.
///
/// Source: the elastica (Bisshopp and Drucker, Large deflection of cantilever
/// beams, 1945), integrated numerically.
pub fn large_deflection(length: f64, ei: f64, f: f64) -> [f64; 2] {
    let alpha = f * length * length / ei;
    // theta'' = -alpha cos(theta) over s = 0..1, theta(0) = 0, theta'(1) = 0:
    // the curvature at the clamp is found by halving.
    let (mut low, mut high) = (0.0, alpha);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if shot(alpha, middle)[1] > 0.0 {
            high = middle;
        } else {
            low = middle;
        }
    }
    let [_, _, x, y] = shot(alpha, 0.5 * (low + high));
    [length * (1.0 - x), length * y]
}

/// Angle, curvature and place of the end of the elastica that starts with
/// `curvature`, by the classical Runge-Kutta method.
fn shot(alpha: f64, curvature: f64) -> [f64; 4] {
    const STEPS: usize = 400;
    let slope = |v: &[f64; 4]| [v[1], -alpha * v[0].cos(), v[0].cos(), v[0].sin()];
    let ahead = |v: &[f64; 4], k: &[f64; 4], h: f64| -> [f64; 4] {
        std::array::from_fn(|i| v[i] + h * k[i])
    };
    let h = 1.0 / STEPS as f64;
    let mut v = [0.0, curvature, 0.0, 0.0];
    for _ in 0..STEPS {
        let a = slope(&v);
        let b = slope(&ahead(&v, &a, 0.5 * h));
        let c = slope(&ahead(&v, &b, 0.5 * h));
        let d = slope(&ahead(&v, &c, h));
        v = std::array::from_fn(|i| v[i] + h / 6.0 * (a[i] + 2.0 * (b[i] + c[i]) + d[i]));
    }
    v
}

#[cfg(test)]
#[path = "hand_tests.rs"]
mod tests;
