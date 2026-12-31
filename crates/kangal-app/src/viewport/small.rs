// SPDX-License-Identifier: AGPL-3.0-or-later
//! Leaving out what is smaller than two pixels while the view moves
//! (`Moving::NoSmall`): in a large product most parts are screws and the
//! like, of which nothing is seen from afar.
//!
//! Decision: a body is measured by the ball around its box, which no turn of
//! the view makes smaller than what is seen of it. So nothing that would
//! cover two pixels is ever missing, and a long thin rod stays.

use super::*;
use std::ops::Range;

/// What is smaller than this many pixels across is left out.
const PIXELS: f64 = 2.0;

/// How long the buffers of the scene are, in vertices: faces, sheets, clear
/// faces, edges, curves, points.
pub(super) type Lengths = [usize; 6];

pub(super) fn lengths(scene: &SceneBuffers, points: usize) -> Lengths {
    [
        scene.faces.len(),
        scene.sheets.len(),
        scene.clear.len(),
        scene.edges.len(),
        scene.curves.len(),
        points,
    ]
}

/// Where a body lies, and its vertices in the buffers of the scene.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub centre: DVec3,
    pub radius: f64,
    pub from: Lengths,
    pub to: Lengths,
}

impl Piece {
    pub(super) fn new((low, high): (DVec3, DVec3), from: Lengths, to: Lengths) -> Piece {
        Piece {
            centre: 0.5 * (low + high),
            radius: 0.5 * (high - low).length(),
            from,
            to,
        }
    }

    /// How large the ball around it is seen, in pixels of the screen, of
    /// which `pixels` are one unit of the view.
    fn seen(&self, cam: &Camera, pixels: f64) -> f64 {
        // Its nearest point, where a perspective view shows it largest.
        let near = (cam.rot * (self.centre - cam.target)).z + self.radius;
        2.0 * self.radius * cam.scale * cam.magnification(near) * pixels
    }
}

impl GpuCache {
    /// What is drawn of the scene while it is seen with `cam` in motion;
    /// `None`: everything.
    pub(super) fn without_small(&self, cam: &Camera, pixels_per_point: f32) -> Option<gpu::Runs> {
        let whole = [
            self.faces.len(),
            self.sheets.len(),
            self.clear.len(),
            self.edges.len(),
            self.curves.len(),
            self.points.len(),
        ];
        without_small(&self.pieces, whole, cam, f64::from(pixels_per_point))
    }
}

/// What is drawn of buffers of these `lengths` without the small ones of
/// `pieces`, which follow each other in them; `None`: everything.
fn without_small(
    pieces: &[Piece],
    lengths: Lengths,
    cam: &Camera,
    pixels: f64,
) -> Option<gpu::Runs> {
    let small: Vec<&Piece> = (pieces.iter())
        .filter(|p| p.seen(cam, pixels) < PIXELS)
        .collect();
    if small.is_empty() {
        return None;
    }
    let kept = |k: usize| -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut at = 0;
        for p in &small {
            if at < p.from[k] {
                out.push(at..p.from[k]);
            }
            at = p.to[k];
        }
        // What stands behind the bodies (a preview) stays.
        if at < lengths[k] {
            out.push(at..lengths[k]);
        }
        out
    };
    Some(gpu::Runs {
        faces: kept(0),
        sheets: kept(1),
        clear: kept(2),
        edges: kept(3),
        curves: kept(4),
        points: kept(5),
    })
}

#[cfg(test)]
#[path = "small_tests.rs"]
#[allow(clippy::single_range_in_vec_init)]
mod tests;
