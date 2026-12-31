// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored form of a [`Sparse`] grid.
//!
//! Little endian: the letters `OXVG`, a version, the frame, the band, then
//! the bricks as runs (`kind`, `length`) and the values as whole numbers of
//! 1/32767 of the band. That is finer than a thousandth of a voxel for
//! bands up to 32 voxels.

use crate::sparse::{brick_dims, INSIDE, OUTSIDE};
use crate::{Frame, Sparse, BRICK, MAX_CELLS};
use glam::DVec3;
use std::fmt;

const LETTERS: &[u8; 4] = b"OXVG";
const VERSION: u32 = 1;
const STEPS: f32 = 32767.0;

/// Why stored bytes are no grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredError {
    /// Not a stored grid at all.
    NotAGrid,
    /// Written by a newer program.
    Version(u32),
    /// Cut short or damaged.
    Damaged,
}

impl fmt::Display for StoredError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoredError::NotAGrid => write!(f, "this is no stored voxel grid"),
            StoredError::Version(v) => write!(f, "the voxel grid has the newer version {v}"),
            StoredError::Damaged => write!(f, "the stored voxel grid is damaged"),
        }
    }
}

impl std::error::Error for StoredError {}

/// Reads numbers one after the other.
pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl Reader<'_> {
    pub(crate) fn take<const N: usize>(&mut self) -> Result<[u8; N], StoredError> {
        let (own, rest) = self.0.split_first_chunk().ok_or(StoredError::Damaged)?;
        self.0 = rest;
        Ok(*own)
    }

    pub(crate) fn u32(&mut self) -> Result<u32, StoredError> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    pub(crate) fn f64(&mut self) -> Result<f64, StoredError> {
        Ok(f64::from_le_bytes(self.take()?))
    }
}

/// The kind of a brick in a run.
fn kind(brick: u32) -> u8 {
    match brick {
        OUTSIDE => 0,
        INSIDE => 1,
        _ => 2,
    }
}

impl Sparse {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = LETTERS.to_vec();
        out.extend(VERSION.to_le_bytes());
        let f = &self.frame;
        for v in [f.origin.x, f.origin.y, f.origin.z, f.cell, self.band()] {
            out.extend(v.to_le_bytes());
        }
        for n in f.dims {
            out.extend((n as u32).to_le_bytes());
        }
        for run in self.bricks.chunk_by(|a, b| kind(*a) == kind(*b)) {
            out.push(kind(run[0]));
            out.extend((run.len() as u32).to_le_bytes());
        }
        for v in &self.values {
            let whole = (v / self.band * STEPS).round() as i16;
            out.extend(whole.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Sparse, StoredError> {
        let mut r = Reader(bytes);
        if r.take::<4>().ok().as_ref() != Some(LETTERS) {
            return Err(StoredError::NotAGrid);
        }
        let version = r.u32()?;
        if version != VERSION {
            return Err(StoredError::Version(version));
        }
        let origin = DVec3::new(r.f64()?, r.f64()?, r.f64()?);
        let (cell, band) = (r.f64()?, r.f64()?);
        let dims = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
        let frame = Frame { origin, cell, dims };
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let bricks = brick_dims(&frame)
            .iter()
            .try_fold(1usize, |a, n| a.checked_mul(*n));
        let count = bricks.filter(|n| (1..=MAX_CELLS).contains(n));
        let (Some(count), true) = (
            count,
            origin.is_finite() && positive(cell) && positive(band),
        ) else {
            return Err(StoredError::Damaged);
        };
        let mut bricks = Vec::new();
        let mut own = 0u32;
        while bricks.len() < count {
            let [kind] = r.take::<1>()?;
            let length = r.u32()? as usize;
            if length == 0 || length > count - bricks.len() {
                return Err(StoredError::Damaged);
            }
            match kind {
                0 => bricks.resize(bricks.len() + length, OUTSIDE),
                1 => bricks.resize(bricks.len() + length, INSIDE),
                2 => {
                    bricks.extend(own..own + length as u32);
                    own += length as u32;
                }
                _ => return Err(StoredError::Damaged),
            }
        }
        if r.0.len() != own as usize * BRICK * BRICK * BRICK * 2 {
            return Err(StoredError::Damaged);
        }
        let band = band as f32;
        let whole =
            r.0.chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]));
        let values = whole.map(|w| f32::from(w) / STEPS * band).collect();
        Ok(Sparse {
            frame,
            band,
            bricks,
            values,
        })
    }
}
