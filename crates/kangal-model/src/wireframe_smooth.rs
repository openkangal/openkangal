// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Projection with its corners and jumps of curvature taken out within a
//! deviation (docs/design/surface-options.md §17). What is new of the
//! curve is laid back onto the support, so the result lies on it as any
//! projection does.

use crate::body::Failure;
use kangal_kernel::gsd_wire::corner::chains;
use kangal_kernel::gsd_wire::smooth::{smooth, SmoothError, SmoothOptions};
use kangal_kernel::wireframe::{fit, project_point, Piece, Target};

/// `pieces`, which lie on `support`, made smooth; `flat`: the support is one
/// plane.
pub(crate) fn smoothed(
    pieces: &[Piece],
    options: &SmoothOptions,
    support: &[Target],
    flat: bool,
) -> Result<Vec<Piece>, Failure> {
    let mut out = Vec::new();
    for run in chains(pieces) {
        let made = smooth(&run, options).map_err(|e| match e {
            SmoothError::Deviation => Failure::from("err_smooth_deviation"),
            _ => Failure::from("err_gsd_no_result"),
        })?;
        for piece in made.pieces {
            let kept = flat || run.iter().any(|(c, _)| *c == piece.0);
            out.push(if kept {
                piece
            } else {
                laid(&piece, support).unwrap_or(piece)
            });
        }
    }
    Ok(out)
}

/// `piece` laid onto the support, its ends where they were (they are on it
/// within the tolerance of a projection already).
fn laid(piece: &Piece, support: &[Target]) -> Option<Piece> {
    let (curve, [a, b]) = piece;
    let foot = |t: f64| project_point(curve.eval(t), support, None).ok().flatten();
    let (p, q) = (curve.eval(*a), curve.eval(*b));
    let (at_a, at_b) = (p - foot(*a)?, q - foot(*b)?);
    let held = |t: f64| {
        let x = (t - a) / (b - a);
        foot(t).map(|f| f + at_a * (1.0 - x) + at_b * x)
    };
    fit(&held, *a, *b, false).ok()
}
