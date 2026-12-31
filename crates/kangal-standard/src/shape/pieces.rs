// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces that many families share.

use super::{Body, Outline};
use crate::family::Refusal;
use std::f64::consts::TAU;

/// A corner of the hexagon over its flat.
const CORNER: f64 = 1.154_700_538_379_251_7;

/// A polygon of `n` equal sides about the origin, `across` from flat to
/// flat (for an even `n`), a corner on X.
pub fn regular_polygon(n: usize, across: f64) -> Outline {
    let step = TAU / n as f64;
    let radius = 0.5 * across / (0.5 * step).cos();
    let corner = |k: usize| {
        let (y, x) = (step * k as f64).sin_cos();
        [radius * x, radius * y]
    };
    Outline::polygon(&(0..n).map(corner).collect::<Vec<_>>())
}

/// A bar with six flats.
pub fn hexagon_prism(piece: u32, across: f64, z0: f64, z1: f64) -> Body {
    Body::drawn(piece, regular_polygon(6, across), z0, z1)
}

/// A hexagon from `z0` to `z1` whose corners are turned off at 30 degrees at
/// the upper end, or at both. Takes the numbers of two pieces.
pub fn hexagon(piece: u32, across: f64, [z0, z1]: [f64; 2], both: bool) -> Result<Body, Refusal> {
    // The flat face left is 95 % of the width across the flats.
    let (out, face) = (0.55 * across * CORNER, 0.475 * across);
    let drop = (out - face) * 30f64.to_radians().tan();
    let mut points = vec![
        [0.0, z0],
        [out, z0],
        [out, z1 - drop],
        [face, z1],
        [0.0, z1],
    ];
    if both {
        points[1] = [face, z0];
        points.insert(2, [out, z0 + drop]);
    }
    let round = Body::turned(piece + 1, Outline::polygon(&points))?;
    hexagon_prism(piece, across, z0, z1).common(&round)
}

/// A bar with six round lobes, `wide` over them, the first on X. The hollows
/// between go in to 72 % of that; one round runs into the next.
pub fn six_lobes(piece: u32, wide: f64, z0: f64, z1: f64) -> Body {
    let (round, hollow, step) = (0.077 * wide, 0.36 * wide, TAU / 12.0);
    let out = 0.5 * wide - round;
    // The radius at which a hollow touches the lobes beside it.
    let along = out * step.cos();
    let bend = (out * out + hollow * hollow - 2.0 * hollow * along - round * round)
        / (2.0 * (along + round - hollow));
    let at = |radius: f64, k: usize| {
        let (y, x) = (step * k as f64).sin_cos();
        [radius * x, radius * y]
    };
    // From a lobe, at an even `k`, to the hollow at `n`.
    let touch = |k: usize, n: usize| {
        let (a, b) = (at(out, k), at(hollow + bend, n));
        let part = round / (round + bend);
        [a[0] + part * (b[0] - a[0]), a[1] + part * (b[1] - a[1])]
    };
    let first = touch(0, 11);
    let mut outline = Outline::start(first[0], first[1]);
    for k in (0..12).step_by(2) {
        let (p, q) = (touch(k, k + 1), touch(k + 2, k + 1));
        outline = outline.arc(at(out, k), true, p[0], p[1]).arc(
            at(hollow + bend, k + 1),
            false,
            q[0],
            q[1],
        );
    }
    Body::drawn(piece, outline, z0, z1)
}
