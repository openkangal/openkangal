// SPDX-License-Identifier: AGPL-3.0-or-later
//! The third-order aberrations, surface by surface (L. Seidel 1856; the
//! sums in the form of W. Welford, Aberrations of Optical Systems, chapter 8,
//! with the part of aspheric surfaces and the two colour errors).

use super::beam::Beam;
use super::first_order::FirstOrder;
use super::System;
use crate::error::OpticsError;

/// Spherical aberration, coma, astigmatism, field curvature, distortion,
/// colour along the axis and across it: S1 to S5, C1 and C2, in mm.
pub type Sums = [f64; 7];

pub const NAMES: [&str; 7] = [
    "Spherical aberration",
    "Coma",
    "Astigmatism",
    "Field curvature",
    "Distortion",
    "Colour along the axis",
    "Colour across the axis",
];

/// The sums of every surface for a beam under `angle`; `nm` are the main,
/// the short and the long wavelength. As a wavefront error at the rim of the
/// pupil and of the field: S1/8, S2/2, S3/2, (S3 + S4)/4, S5/2, C1/2, C2.
pub fn third_order(
    system: &System,
    first: &FirstOrder,
    beam: &Beam,
    angle: f64,
    nm: [f64; 3],
) -> Result<Vec<Sums>, OpticsError> {
    let main = system.colour(nm[0])?;
    let n = system.signed(&main);
    let short = system.signed(&system.colour(nm[1])?);
    let long = system.signed(&system.colour(nm[2])?);
    let rim = system.near(system.marginal(first, beam, &n), &n);
    let chief = system.near(system.chief(first, angle, &n), &n);
    let one = |i: usize| {
        let s = &system.surfaces[i].shape;
        let c = s.curvature;
        let (n1, n2) = (n[i], n[i + 1]);
        let (y, yb) = (rim[i].y, chief[i].y);
        let a = rim[i].w + n1 * y * c;
        let ab = chief[i].w + n1 * yb * c;
        // The invariant of Lagrange.
        let h = chief[i].w * y - rim[i].w * yb;
        let steeper = rim[i + 1].w / (n2 * n2) - rim[i].w / (n1 * n1);
        let inverse = 1.0 / n2 - 1.0 / n1;
        let squares = 1.0 / (n2 * n2) - 1.0 / (n1 * n1);
        let spread = (short[i + 1] - long[i + 1]) / n2 - (short[i] - long[i]) / n1;
        // What is not a sphere: 8·a4 + k·c³.
        let bent = (8.0 * s.fourth() + s.conic * c.powi(3)) * (n2 - n1);
        [
            -a * a * y * steeper + bent * y.powi(4),
            -a * ab * y * steeper + bent * y.powi(3) * yb,
            -ab * ab * y * steeper + bent * y * y * yb * yb,
            -h * h * c * inverse,
            -ab * (ab * ab * y * squares - (h + ab * y) * yb * c * inverse) + bent * y * yb.powi(3),
            a * y * spread,
            ab * y * spread,
        ]
    };
    Ok((0..system.surfaces.len()).map(one).collect())
}

/// The sums of the whole lens.
pub fn total(of: &[Sums]) -> Sums {
    let mut out = [0.0; 7];
    for s in of {
        for (sum, v) in out.iter_mut().zip(s) {
            *sum += v;
        }
    }
    out
}
