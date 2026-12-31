// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signed distances kept near the surface only.
//!
//! The grid is cut into bricks of [`BRICK`]³ cubes. A brick farther from the
//! surface than the band holds one number, `+band` outside and `−band`
//! inside; the others hold a value for each cube. Values are cut at the
//! band, so the whole field is a bound of the distance. The layout follows
//! the idea of sparse volumes with a narrow band (Museth, "VDB:
//! high-resolution sparse volumes with dynamic topology", 2013), with one
//! level of bricks.

use crate::{threads, Dense, Frame, FrameError, Range, Samples};
use glam::DVec3;
use std::fmt;

/// Cubes along a side of a brick.
pub const BRICK: usize = 8;
pub(crate) const BRICK_CELLS: usize = BRICK * BRICK * BRICK;

/// The most bricks with values of their own: 2 GB.
pub(crate) const MAX_BRICKS: usize = 1 << 20;

/// Signed distances near a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Sparse {
    pub(crate) frame: Frame,
    pub(crate) band: f32,
    /// For each brick its place in `values`, or [`INSIDE`] or [`OUTSIDE`].
    pub(crate) bricks: Vec<u32>,
    pub(crate) values: Vec<f32>,
}

pub(crate) const INSIDE: u32 = u32::MAX;
pub(crate) const OUTSIDE: u32 = u32::MAX - 1;

/// Why a sparse grid could not be made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SparseError {
    Frame(FrameError),
    /// The band is under two cubes: the surface could not be read smoothly.
    Band,
    /// The surface passes more bricks than can be held.
    TooFine {
        bricks: usize,
        limit: usize,
    },
    Stopped,
}

impl fmt::Display for SparseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SparseError::Frame(e) => e.fmt(f),
            SparseError::Band => write!(f, "the band around the surface needs two voxels or more"),
            SparseError::TooFine { bricks, limit } => write!(
                f,
                "the surface passes {bricks} bricks of voxels, at most {limit} fit: use a larger voxel"
            ),
            SparseError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for SparseError {}

impl From<FrameError> for SparseError {
    fn from(e: FrameError) -> SparseError {
        SparseError::Frame(e)
    }
}

/// Bricks along each axis.
pub(crate) fn brick_dims(frame: &Frame) -> [usize; 3] {
    frame.dims.map(|n| n.div_ceil(BRICK))
}

impl Sparse {
    /// Samples `distance`, which must never be larger than the true distance
    /// (a bound: its value changes by at most the way gone). Bricks far from
    /// the surface cost one value.
    pub fn of(
        frame: Frame,
        band: f64,
        distance: impl Fn(DVec3) -> f64 + Sync,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Sparse, SparseError> {
        if !(band.is_finite() && band >= 2.0 * frame.cell) {
            return Err(SparseError::Band);
        }
        let dims = brick_dims(&frame);
        let count = dims[0] * dims[1] * dims[2];
        // The table of bricks alone must fit.
        if count > crate::MAX_CELLS {
            return Err(FrameError::TooMany {
                cells: frame.len() as f64,
                limit: crate::MAX_CELLS.saturating_mul(BRICK_CELLS),
            }
            .into());
        }
        let half = 0.5 * BRICK as f64 * frame.cell;
        let reach = band + half * 3f64.sqrt() * (1.0 + 1e-9);
        let corner = |b: usize| {
            [b % dims[0], b / dims[0] % dims[1], b / (dims[0] * dims[1])].map(|v| v * BRICK)
        };
        let layer = dims[0] * dims[1];
        let far = threads::map(dims[2], |k| {
            (k * layer..(k + 1) * layer)
                .map(|b| {
                    let c = corner(b).map(|v| v as f64 * frame.cell);
                    let middle = frame.origin + DVec3::from_array(c) + DVec3::splat(half);
                    let d = if stopped() { reach } else { distance(middle) };
                    if d >= reach {
                        Some(OUTSIDE)
                    } else if d <= -reach {
                        Some(INSIDE)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        })
        .concat();
        let near: Vec<usize> = (0..count).filter(|&b| far[b].is_none()).collect();
        if near.len() > MAX_BRICKS {
            return Err(SparseError::TooFine {
                bricks: near.len(),
                limit: MAX_BRICKS,
            });
        }
        let filled = threads::map(near.len(), |n| {
            let lo = corner(near[n]);
            let value = |c: usize| {
                // Cubes of the last bricks past the grid are sampled too.
                let at = [
                    lo[0] + c % BRICK,
                    lo[1] + c / BRICK % BRICK,
                    lo[2] + c / (BRICK * BRICK),
                ];
                (distance(frame.centre(at)).clamp(-band, band)) as f32
            };
            if stopped() {
                return Vec::new();
            }
            (0..BRICK_CELLS).map(value).collect::<Vec<f32>>()
        });
        if stopped() {
            return Err(SparseError::Stopped);
        }
        Ok(Sparse::assemble(frame, band as f32, &far, filled))
    }

    pub(crate) fn assemble(
        frame: Frame,
        band: f32,
        far: &[Option<u32>],
        filled: Vec<Vec<f32>>,
    ) -> Sparse {
        let mut values = Vec::with_capacity(filled.len() * BRICK_CELLS);
        let mut filled = filled.into_iter();
        let bricks = far
            .iter()
            .map(|f| {
                f.unwrap_or_else(|| {
                    let own = filled.next().expect("a list for every near brick");
                    // The band may lie wholly outside the brick.
                    if own.iter().all(|v| *v >= band) {
                        return OUTSIDE;
                    }
                    if own.iter().all(|v| *v <= -band) {
                        return INSIDE;
                    }
                    let at = (values.len() / BRICK_CELLS) as u32;
                    values.extend_from_slice(&own);
                    at
                })
            })
            .collect();
        Sparse {
            frame,
            band,
            bricks,
            values,
        }
    }

    /// The band of `grid`, which holds distances.
    pub fn of_dense(grid: &Dense<f32>, band: f64) -> Result<Sparse, SparseError> {
        if !(band.is_finite() && band >= 2.0 * grid.frame().cell) {
            return Err(SparseError::Band);
        }
        let frame = *grid.frame();
        let dims = brick_dims(&frame);
        let band = band as f32;
        let count = dims[0] * dims[1] * dims[2];
        let filled = threads::map(count, |b| {
            let lo = [b % dims[0], b / dims[0] % dims[1], b / (dims[0] * dims[1])];
            (0..BRICK_CELLS)
                .map(|c| {
                    let own = [c % BRICK, c / BRICK % BRICK, c / (BRICK * BRICK)];
                    let at = [0, 1, 2].map(|a| (lo[a] * BRICK + own[a]).min(frame.dims[a] - 1));
                    grid.get(at).clamp(-band, band)
                })
                .collect::<Vec<f32>>()
        });
        Ok(Sparse::assemble(frame, band, &vec![None; count], filled))
    }

    /// How far from the surface values are kept.
    pub fn band(&self) -> f64 {
        f64::from(self.band)
    }

    /// Bricks that hold values, and all of them.
    pub fn bricks(&self) -> (usize, usize) {
        (self.values.len() / BRICK_CELLS, self.bricks.len())
    }

    /// The memory of the values, bytes.
    pub fn memory(&self) -> usize {
        4 * (self.values.len() + self.bricks.len())
    }

    /// Bounds over bricks, for [`Range::over`] with brick numbers.
    pub fn brick_range(&self) -> Range {
        let dims = brick_dims(&self.frame);
        Range::over_cubes(dims, |b| {
            match self.bricks[b[0] + dims[0] * (b[1] + dims[1] * b[2])] {
                INSIDE => [-self.band; 2],
                OUTSIDE => [self.band; 2],
                at => {
                    let from = at as usize * BRICK_CELLS;
                    let own = &self.values[from..from + BRICK_CELLS];
                    own.iter().fold([f32::INFINITY, f32::NEG_INFINITY], |b, v| {
                        [b[0].min(*v), b[1].max(*v)]
                    })
                }
            }
        })
    }
}

impl Samples for Sparse {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn value(&self, at: [usize; 3]) -> f32 {
        let dims = brick_dims(&self.frame);
        let b = at.map(|v| v / BRICK);
        match self.bricks[b[0] + dims[0] * (b[1] + dims[1] * b[2])] {
            INSIDE => -self.band,
            OUTSIDE => self.band,
            n => {
                let c = at.map(|v| v % BRICK);
                self.values[n as usize * BRICK_CELLS + c[0] + BRICK * (c[1] + BRICK * c[2])]
            }
        }
    }
}
