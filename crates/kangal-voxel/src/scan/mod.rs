// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signed distances of a triangle mesh, also an open one such as a scan
//! (docs/design/voxel-grid.md, *From a mesh*).
//!
//! Loose pieces are left out and holes are capped. The winding number of
//! the capped mesh says what is inside; the distance is that to the
//! nearest triangle. Only bricks near the surface are filled, so a fine
//! grid of a large part takes the memory of its surface.

mod caps;
mod clean;
pub mod enclosed;
#[cfg(test)]
mod limits_tests;
mod rims;
#[cfg(test)]
mod tests;

use crate::sparse::{brick_dims, SparseError, BRICK_CELLS, INSIDE, MAX_BRICKS, OUTSIDE};
use crate::triangle_tree::{self as tree, Tree, Triangle};
use crate::{threads, Frame, FrameError, Sparse, BRICK, MAX_CELLS};
use glam::DVec3;
use std::fmt;

/// How a mesh is taken into a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The side of a voxel.
    pub voxel: f64,
    /// How far from the surface distances are kept.
    pub band: f64,
    /// The largest hole to close, as the width of a round one of its area; 0
    /// closes all.
    pub holes: f64,
    /// Pieces with less than this share (0 to 1) of the area of the largest
    /// are left out.
    pub pieces: f64,
}

/// What was done to the mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// Holes closed, and the size of the largest.
    pub holes: usize,
    pub largest: f64,
    /// Loose pieces left out.
    pub pieces: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScanError {
    /// No triangle, or nothing inside.
    Empty,
    /// Holes larger than the largest to close: how many, and the largest.
    Open {
        holes: usize,
        largest: f64,
    },
    Grid(SparseError),
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::Empty => write!(f, "the mesh encloses nothing"),
            ScanError::Open { holes, largest } => {
                write!(f, "holes left open: {holes}, the largest {largest:.3} mm")
            }
            ScanError::Grid(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ScanError {}

impl From<SparseError> for ScanError {
    fn from(e: SparseError) -> ScanError {
        ScanError::Grid(e)
    }
}

/// A voxel that keeps the detail of the mesh: about the side of its
/// triangles, but between a 400th and a 60th of its box.
pub fn usual_voxel(points: &[DVec3], triangles: &[[u32; 3]]) -> Option<f64> {
    let own = clean::sound(points, triangles);
    let corners = || own.iter().flatten().map(|&i| points[i as usize]);
    let first = corners().next()?;
    let (lo, hi) = corners().fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let area: f64 = own
        .iter()
        .map(|t| tree::area_normal(&t.map(|i| points[i as usize])).length())
        .sum();
    let side = (area / own.len() as f64 * 4.0 / 3f64.sqrt()).sqrt();
    let box_size = (hi - lo).length();
    let voxel = side.clamp(box_size / 400.0, box_size / 60.0);
    // Two digits are enough.
    let parts = 10f64.powf(1.0 - voxel.log10().floor());
    let round = (voxel * parts).round() / parts;
    (round.is_normal() && round > 0.0).then_some(round)
}

/// Caps are cut into about so many triangles at most.
const MOST_CAPS: f64 = 2e6;

/// The mesh as two trees: one for the winding number, one for distances.
struct Solid {
    winding: Tree,
    skin: Tree,
    /// -1 for a mesh whose triangles face inwards.
    turned: f64,
}

impl Solid {
    fn inside(&self, p: DVec3) -> bool {
        self.turned * self.winding.winding(p) > 0.5
    }
}

/// The distances of the mesh `triangles` over `points`, seen from outside
/// counter-clockwise.
pub fn grid_of(
    points: &[DVec3],
    triangles: &[[u32; 3]],
    options: &Options,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<(Sparse, Report), ScanError> {
    let Options { voxel, band, .. } = *options;
    if !(band.is_finite() && band >= 2.0 * voxel) {
        return Err(SparseError::Band.into());
    }
    let mut own = clean::sound(points, triangles);
    if own.is_empty() {
        return Err(ScanError::Empty);
    }
    // The largest piece itself always stays.
    let least = options.pieces.clamp(0.0, 1.0);
    let pieces = clean::drop_pieces(points, &mut own, least);
    let holes = caps::holes(points, &own, stopped);
    if stopped() {
        return Err(SparseError::Stopped.into());
    }
    let largest = holes.first().map_or(0.0, |h| h.size);
    if options.holes > 0.0 {
        let left = holes.iter().filter(|h| h.size > options.holes).count();
        if left > 0 {
            return Err(ScanError::Open {
                holes: left,
                largest,
            });
        }
    }
    let scanned: Vec<Triangle> = own.iter().map(|t| t.map(|i| points[i as usize])).collect();
    let (lo, hi) = scanned
        .iter()
        .flatten()
        .fold((scanned[0][0], scanned[0][0]), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    let frame = Frame::around(lo, hi, voxel, 2).map_err(SparseError::from)?;
    let count = holes.len();
    let caps: Vec<Triangle> = holes.into_iter().flat_map(|h| h.cap).collect();
    let solid = solid(scanned, caps, voxel, lo, stopped)?;
    let grid = fill(&solid, frame, band, stopped)?;
    let report = Report {
        holes: count,
        largest,
        pieces,
    };
    Ok((grid, report))
}

fn solid(
    scanned: Vec<Triangle>,
    caps: Vec<Triangle>,
    voxel: f64,
    from: DVec3,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Solid, ScanError> {
    // Small pieces, also for the winding number: the long triangles of a fan
    // are never far, and each would be looked at for every voxel.
    let side = caps::side(&caps, 1.5 * voxel, MOST_CAPS);
    let mut small = Vec::new();
    for t in caps {
        caps::cut(t, side, &mut small);
    }
    let whole: Vec<Triangle> = scanned.iter().chain(&small).copied().collect();
    let volume: f64 = whole
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|p| p - from);
            a.dot(b.cross(c)) / 6.0
        })
        .sum();
    if volume == 0.0 || !volume.is_finite() {
        return Err(ScanError::Empty);
    }
    let mut solid = Solid {
        winding: Tree::new(whole),
        skin: Tree::new(Vec::new()),
        turned: volume.signum(),
    };
    // Only what parts inside from outside is skin: the cap of an underside
    // runs over the bores that go through it.
    const PIECE: usize = 256;
    let kept = threads::map(small.len().div_ceil(PIECE), |n| {
        if stopped() {
            return Vec::new();
        }
        let own = &small[n * PIECE..((n + 1) * PIECE).min(small.len())];
        own.iter()
            .filter(|t| {
                let m = (t[0] + t[1] + t[2]) / 3.0;
                let Some(n) = tree::area_normal(t).try_normalize() else {
                    return false;
                };
                let off = 0.05 * voxel * n;
                solid.inside(m + off) != solid.inside(m - off)
            })
            .copied()
            .collect::<Vec<_>>()
    });
    if stopped() {
        return Err(SparseError::Stopped.into());
    }
    let skin = scanned.into_iter().chain(kept.into_iter().flatten());
    solid.skin = Tree::new(skin.collect());
    Ok(solid)
}

/// The sides of places in a row: two places nearer to each other than to the
/// surface together are on one side of it. That spares most winding
/// numbers.
fn same_side(a: f64, b: f64, apart: f64) -> bool {
    a + b > apart * (1.0 + 1e-6)
}

fn fill(
    solid: &Solid,
    frame: Frame,
    band: f64,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Sparse, SparseError> {
    let dims = brick_dims(&frame);
    let count = dims[0].saturating_mul(dims[1]).saturating_mul(dims[2]);
    if count > MAX_CELLS {
        return Err(FrameError::TooMany {
            cells: frame.len() as f64,
            limit: MAX_CELLS.saturating_mul(BRICK_CELLS),
        }
        .into());
    }
    let size = BRICK as f64 * frame.cell;
    let reach = band + 0.5 * size * 3f64.sqrt() * (1.0 + 1e-9);
    // Rows of bricks: far ones get their side, near ones none.
    let far = threads::map(dims[1] * dims[2], |row| {
        let (j, k) = (row % dims[1], row / dims[1]);
        let mut before: Option<(f64, bool)> = None;
        (0..dims[0])
            .map(|i| {
                if stopped() {
                    return Some(OUTSIDE);
                }
                let at = DVec3::new(i as f64 + 0.5, j as f64 + 0.5, k as f64 + 0.5);
                let p = frame.origin + at * size;
                // Far enough for the next brick to be on the same side.
                let d = solid.skin.distance(p, 2.0 * reach);
                if d < reach {
                    before = None;
                    return None;
                }
                let inside = match before {
                    Some((e, side)) if same_side(d, e, size) => side,
                    _ => solid.inside(p),
                };
                before = Some((d, inside));
                Some(if inside { INSIDE } else { OUTSIDE })
            })
            .collect::<Vec<_>>()
    })
    .concat();
    if stopped() {
        return Err(SparseError::Stopped);
    }
    let near: Vec<usize> = (0..count).filter(|&b| far[b].is_none()).collect();
    if near.len() > MAX_BRICKS {
        return Err(SparseError::TooFine {
            bricks: near.len(),
            limit: MAX_BRICKS,
        });
    }
    let filled = threads::map(near.len(), |n| {
        if stopped() {
            return Vec::new();
        }
        let b = near[n];
        let lo = [b % dims[0], b / dims[0] % dims[1], b / (dims[0] * dims[1])].map(|v| v * BRICK);
        brick(solid, &frame, band, lo)
    });
    if stopped() {
        return Err(SparseError::Stopped);
    }
    Ok(Sparse::assemble(frame, band as f32, &far, filled))
}

/// The values of the brick whose first voxel is `lo`.
fn brick(solid: &Solid, frame: &Frame, band: f64, lo: [usize; 3]) -> Vec<f32> {
    let cell = frame.cell;
    let mut out = vec![0f32; BRICK_CELLS];
    for c in 0..BRICK_CELLS {
        let own = [c % BRICK, c / BRICK % BRICK, c / (BRICK * BRICK)];
        let p = frame.centre([0, 1, 2].map(|a| lo[a] + own[a]));
        // The voxels before it along x, y and z.
        let steps = [1, BRICK, BRICK * BRICK];
        let before = (0..3)
            .filter(|&a| own[a] > 0)
            .map(|a| f64::from(out[c - steps[a]]));
        let most = before
            .clone()
            .fold(band, |m, v| m.min((v.abs() + cell) * (1.0 + 1e-6)));
        let d = solid.skin.distance(p, most);
        let side = before
            .clone()
            .find(|v| same_side(v.abs(), d, cell))
            .map(|v| v < 0.0);
        let inside = side.unwrap_or_else(|| solid.inside(p));
        out[c] = if inside { -d } else { d } as f32;
    }
    out
}
