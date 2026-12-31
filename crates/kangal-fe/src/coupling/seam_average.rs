// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bending of a seam, averaged along it. The pieces of a seam are often
//! shorter than the elements beside them; their moments then jump about the
//! true course, also in sign, and the largest one would go into the rating.
//! Each is spread evenly over one element to either side. What would go
//! beyond an end of the seam is turned back there, so the moment of the whole
//! seam stays as it is, and an even bending stays even.
//! Design: `docs/design/mesh-connections.md`, "Seams".

use super::seam::SeamPiece;
use super::vec3::{add_scaled, dot, norm, sub, V3};

/// Pieces whose directions differ by more (30°) meet in a corner: the moment
/// about one is none about the other.
const SAME_WAY: f64 = 0.866;

/// The moments about the `pieces` of a seam for each mm, `bending`, averaged
/// over the length `element` to either side.
pub fn averaged_bending(pieces: &[SeamPiece], bending: &[f64], element: f64) -> Vec<f64> {
    let mut out = bending.to_vec();
    if !(element > 0.0 && element.is_finite()) || pieces.len() != bending.len() {
        return out;
    }
    let mut from = 0;
    while from < pieces.len() {
        let mut to = from + 1;
        while to < pieces.len() && go_on(&pieces[to - 1], &pieces[to]) {
            to += 1;
        }
        let run = &pieces[from..to];
        let round = run.len() > 2 && go_on(&run[run.len() - 1], &run[0]);
        let lengths: Vec<f64> = run.iter().map(|p| p.length).collect();
        out[from..to].copy_from_slice(&spread(&lengths, &bending[from..to], element, round));
        from = to;
    }
    out
}

/// Does piece `b` begin where `a` ends, nearly in the same direction? The
/// pieces may point against the way they follow each other.
fn go_on(a: &SeamPiece, b: &SeamPiece) -> bool {
    let end = |p: &SeamPiece, by: f64| -> V3 { add_scaled(p.at, by * p.length, p.along) };
    let met = |by: f64| norm(sub(end(a, by), end(b, -by))) <= 0.3 * a.length.min(b.length);
    dot(a.along, b.along) > SAME_WAY && (met(0.5) || met(-0.5))
}

/// The even spread of densities over pieces of these `lengths` in a line;
/// `round`: the line is closed.
fn spread(lengths: &[f64], density: &[f64], reach: f64, round: bool) -> Vec<f64> {
    let whole: f64 = lengths.iter().sum();
    // Farther than once along the seam everything is even already.
    let reach = reach.min(whole);
    // The second integral of an even spread over `reach` to either side.
    let twice = |x: f64| {
        if x <= -reach {
            0.0
        } else if x >= reach {
            x
        } else {
            (x + reach).powi(2) / (4.0 * reach)
        }
    };
    let passed = |[s, t]: [f64; 2], [u, v]: [f64; 2]| {
        twice(t - u) - twice(t - v) - twice(s - u) + twice(s - v)
    };
    let mut ends = Vec::with_capacity(lengths.len());
    let mut at = 0.0;
    for l in lengths {
        ends.push([at, at + l]);
        at += l;
    }
    let part = |to: [f64; 2], [u, v]: [f64; 2]| -> f64 {
        let images = [-1.0, 0.0, 1.0].map(|k| {
            if round {
                passed(to, [u + k * whole, v + k * whole])
            } else {
                let by = 2.0 * k * whole;
                passed(to, [u + by, v + by]) + passed(to, [by - v, by - u])
            }
        });
        images.iter().sum()
    };
    (ends.iter().zip(lengths))
        .map(|(to, l)| {
            let sum = ends.iter().zip(density).map(|(e, d)| d * part(*to, *e));
            sum.sum::<f64>() / l
        })
        .collect()
}

#[cfg(test)]
#[path = "seam_average_tests.rs"]
mod tests;
