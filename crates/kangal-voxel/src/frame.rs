// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the cubes of a grid lie in space.

use glam::DVec3;
use std::fmt;

/// The most cubes a [`crate::Dense`] grid may have.
pub const MAX_CELLS: usize = 1 << 28;

/// A regular grid of cubes along x, y and z. Cube `(i, j, k)` spans
/// `origin + [i, i+1] × [j, j+1] × [k, k+1] · cell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: DVec3,
    /// The side of a cube.
    pub cell: f64,
    /// Cubes along x, y and z.
    pub dims: [usize; 3],
}

/// Why a grid cannot be laid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameError {
    /// The side of a cube is no positive number.
    Cell,
    /// The box is empty or not finite.
    Box,
    /// More cubes than a grid may have.
    TooMany { cells: f64, limit: usize },
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Cell => write!(f, "the voxel size must be a positive number"),
            FrameError::Box => write!(f, "the box of the grid is empty"),
            FrameError::TooMany { cells, limit } => write!(
                f,
                "{:.1} million voxels; at most {} million fit: use a larger voxel",
                cells / 1e6,
                limit / 1_000_000
            ),
        }
    }
}

impl std::error::Error for FrameError {}

impl Frame {
    /// The grid of cubes of side `cell` over the box `[lo, hi]`, with `spare`
    /// more cubes on every side. The box is centred in the grid, so a box
    /// that is symmetric about its middle stays so.
    pub fn around(lo: DVec3, hi: DVec3, cell: f64, spare: usize) -> Result<Frame, FrameError> {
        if !(cell.is_finite() && cell > 0.0) {
            return Err(FrameError::Cell);
        }
        if !(lo.is_finite() && hi.is_finite() && lo.cmplt(hi).all()) {
            return Err(FrameError::Box);
        }
        // A length that is a whole number of cubes but for rounding.
        let whole = ((hi - lo) / cell - DVec3::splat(1e-6))
            .ceil()
            .max(DVec3::ONE);
        let n = whole + DVec3::splat(2.0 * spare as f64);
        let cells = n.x * n.y * n.z;
        // Past this a sparse grid has no use either.
        if cells > 1e15 || n.max_element() > usize::MAX as f64 {
            return Err(FrameError::TooMany {
                cells,
                limit: MAX_CELLS,
            });
        }
        Ok(Frame {
            origin: (lo + hi) * 0.5 - n * (0.5 * cell),
            cell,
            dims: [n.x as usize, n.y as usize, n.z as usize],
        })
    }

    /// The number of cubes; `usize::MAX` when there are more.
    pub fn len(&self) -> usize {
        self.dims[0]
            .saturating_mul(self.dims[1])
            .saturating_mul(self.dims[2])
    }

    pub fn is_empty(&self) -> bool {
        self.dims.contains(&0)
    }

    /// Whether a value for every cube can be held.
    pub fn check_dense(&self) -> Result<(), FrameError> {
        if self.len() > MAX_CELLS {
            return Err(FrameError::TooMany {
                cells: self.len() as f64,
                limit: MAX_CELLS,
            });
        }
        Ok(())
    }

    /// The place of cube `at` in a list of all cubes, x first, then y.
    pub fn index(&self, at: [usize; 3]) -> usize {
        at[0] + self.dims[0] * (at[1] + self.dims[1] * at[2])
    }

    /// The cube at place `index`.
    pub fn cube(&self, index: usize) -> [usize; 3] {
        let [nx, ny, _] = self.dims;
        [index % nx, index / nx % ny, index / (nx * ny)]
    }

    /// The middle of a cube.
    pub fn centre(&self, at: [usize; 3]) -> DVec3 {
        self.origin
            + DVec3::new(at[0] as f64 + 0.5, at[1] as f64 + 0.5, at[2] as f64 + 0.5) * self.cell
    }

    /// `p` in cubes from the middle of cube `(0, 0, 0)`.
    pub fn local(&self, p: DVec3) -> DVec3 {
        (p - self.origin) / self.cell - DVec3::splat(0.5)
    }

    /// The cube `p` lies in.
    pub fn cube_at(&self, p: DVec3) -> Option<[usize; 3]> {
        let q = ((p - self.origin) / self.cell).floor();
        let dims = DVec3::new(
            self.dims[0] as f64,
            self.dims[1] as f64,
            self.dims[2] as f64,
        );
        (q.cmpge(DVec3::ZERO).all() && q.cmplt(dims).all()).then_some([
            q.x as usize,
            q.y as usize,
            q.z as usize,
        ])
    }

    /// The low and the high corner.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let size = DVec3::new(
            self.dims[0] as f64,
            self.dims[1] as f64,
            self.dims[2] as f64,
        ) * self.cell;
        (self.origin, self.origin + size)
    }

    /// The volume of a cube.
    pub fn cell_volume(&self) -> f64 {
        self.cell * self.cell * self.cell
    }
}
