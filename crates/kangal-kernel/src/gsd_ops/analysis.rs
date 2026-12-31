// SPDX-License-Identifier: AGPL-3.0-or-later
//! The readings of the CAD analyses (docs/design/gsd-offset-extrapolate-blend.md
//! §5): the draft angle of a face at a point and the principal curvatures of
//! a surface (how faces meet: [`joints`](super::joints)). The colour maps and
//! needles of the analyses are made from these readings by the application.

use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// The draft angle (radians) of a face with the outward unit normal `n`
/// against the pull direction `pull`: 0 on a face along the pull, positive
/// when the face turns towards the pull (it leaves the mould that way),
/// negative when it turns against it.
pub fn draft_angle(n: DVec3, pull: DVec3) -> f64 {
    let p = pull.normalize_or_zero();
    n.normalize_or_zero().dot(p).clamp(-1.0, 1.0).asin()
}

/// The curvatures of a surface at a point, against its outward normal
/// (positive: the surface bends towards the normal, as inside a cup).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curvatures {
    /// The smaller and the larger principal curvature (1/mm).
    pub min: f64,
    pub max: f64,
    /// Their unit directions.
    pub min_dir: DVec3,
    pub max_dir: DVec3,
}

impl Curvatures {
    pub fn gaussian(&self) -> f64 {
        self.min * self.max
    }

    pub fn mean(&self) -> f64 {
        0.5 * (self.min + self.max)
    }
}

/// The principal curvatures of `surface` at `uv` against the unit normal
/// `n`. `None` where the parameters are degenerate (a pole).
pub fn curvatures(surface: &Surface, uv: DVec2, n: DVec3) -> Option<Curvatures> {
    let [su, sv] = surface.d1(uv);
    let [suu, suv, svv] = surface.d2(uv);
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let (l, m, nn) = (suu.dot(n), suv.dot(n), svv.dot(n));
    let det = e * g - f * f;
    if !(det > 1e-24) {
        return None;
    }
    let k_gauss = (l * nn - m * m) / det;
    let k_mean = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
    let root = (k_mean * k_mean - k_gauss).max(0.0).sqrt();
    let (kmin, kmax) = (k_mean - root, k_mean + root);
    // A principal direction a·Su + b·Sv solves (L − k·E)a + (M − k·F)b = 0.
    let dir = |k: f64| -> DVec3 {
        let (a1, b1) = (l - k * e, m - k * f);
        let (a2, b2) = (m - k * f, nn - k * g);
        let (a, b) = if a1.abs() + b1.abs() >= a2.abs() + b2.abs() {
            (b1, -a1)
        } else {
            (b2, -a2)
        };
        let d = su * a + sv * b;
        if d.length() > 1e-12 {
            d.normalize()
        } else {
            su.normalize_or_zero()
        }
    };
    let max_dir = dir(kmax);
    let min_dir = n.cross(max_dir).normalize_or_zero();
    (kmin.is_finite() && kmax.is_finite()).then_some(Curvatures {
        min: kmin,
        max: kmax,
        min_dir: if root > 1e-12 {
            min_dir
        } else {
            su.normalize_or_zero()
        },
        // Where it bends alike all round every direction is one of both; they
        // still have to be square to each other for who builds a bend of them.
        max_dir: if root > 1e-12 {
            max_dir
        } else {
            su.normalize_or_zero().cross(n).normalize_or_zero()
        },
    })
}

/// Points of a curve's porcupine (curvature comb): the curve's samples
/// with the comb's teeth. See [`crate::bspline::comb_lines`].
pub fn porcupine(
    curve: &crate::curve::Curve,
    range: [f64; 2],
    count: usize,
    scale_percent: f64,
) -> Vec<crate::bspline::CombLine> {
    let ders = |t: f64| [curve.eval(t), curve.d1(t), curve.d2(t)];
    match crate::bspline::comb_samples(ders, range, count) {
        Ok(samples) => crate::bspline::comb_lines(&samples, scale_percent),
        Err(_) => Vec::new(),
    }
}
