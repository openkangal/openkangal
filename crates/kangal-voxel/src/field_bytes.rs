// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored form of a [`Dense`] grid of numbers (docs/design/voxel-grid.md).
//!
//! Little endian: the letters `OXVF`, a version, the frame, the least and the
//! greatest value, then a 16-bit whole number for every cube, x first: 0 is
//! the least value and 65535 the greatest.

use crate::bytes::{Reader, StoredError};
use crate::{Dense, Frame, MAX_CELLS};
use glam::DVec3;

const LETTERS: &[u8; 4] = b"OXVF";
const VERSION: u32 = 1;
const STEPS: f64 = 65535.0;

impl Dense<f32> {
    /// The bytes of the grid; a value that is no number is kept as the least.
    pub fn to_bytes(&self) -> Vec<u8> {
        let finite = || self.values().iter().filter(|v| v.is_finite());
        let least = finite().fold(f32::INFINITY, |a, v| a.min(*v));
        let most = finite().fold(f32::NEG_INFINITY, |a, v| a.max(*v));
        let (least, most) = if least <= most {
            (f64::from(least), f64::from(most))
        } else {
            (0.0, 0.0)
        };
        let f = self.frame();
        let mut out = LETTERS.to_vec();
        out.extend(VERSION.to_le_bytes());
        for v in [f.origin.x, f.origin.y, f.origin.z, f.cell, least, most] {
            out.extend(v.to_le_bytes());
        }
        for n in f.dims {
            out.extend((n as u32).to_le_bytes());
        }
        let scale = if most > least {
            STEPS / (most - least)
        } else {
            0.0
        };
        for v in self.values() {
            // The cast holds what is out of range at the ends, and makes 0
            // of what is no number.
            let whole = ((f64::from(*v) - least) * scale).round() as u16;
            out.extend(whole.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Dense<f32>, StoredError> {
        let mut r = Reader(bytes);
        if r.take::<4>().ok().as_ref() != Some(LETTERS) {
            return Err(StoredError::NotAGrid);
        }
        let version = r.u32()?;
        if version != VERSION {
            return Err(StoredError::Version(version));
        }
        let origin = DVec3::new(r.f64()?, r.f64()?, r.f64()?);
        let (cell, least, most) = (r.f64()?, r.f64()?, r.f64()?);
        let dims = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
        let count = dims.iter().try_fold(1usize, |a, n| a.checked_mul(*n));
        let count = count.filter(|n| (1..=MAX_CELLS).contains(n));
        let good = origin.is_finite()
            && cell.is_finite()
            && cell > 0.0
            && least.is_finite()
            && most.is_finite()
            && least <= most;
        if !good || count.is_none_or(|n| r.0.len() != 2 * n) {
            return Err(StoredError::Damaged);
        }
        let step = (most - least) / STEPS;
        let values =
            r.0.chunks_exact(2)
                .map(|b| (least + step * f64::from(u16::from_le_bytes([b[0], b[1]]))) as f32)
                .collect();
        Ok(Dense::new(Frame { origin, cell, dims }, values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_comes_back_within_a_step_and_damage_is_refused() {
        let frame = Frame::around(DVec3::ZERO, DVec3::new(5.0, 4.0, 3.0), 0.5, 0).unwrap();
        let grid = Dense::of(frame, |p| (p.x * 1.5 - p.y) as f32).unwrap();
        let bytes = grid.to_bytes();
        let back = Dense::from_bytes(&bytes).unwrap();
        assert_eq!(back.frame(), grid.frame());
        for (a, b) in back.values().iter().zip(grid.values()) {
            assert!((a - b).abs() < 12.0 / 65535.0, "{a} is not {b}");
        }
        assert_eq!(
            Dense::from_bytes(&bytes[..bytes.len() - 1]).map(|_| ()),
            Err(StoredError::Damaged)
        );
        assert_eq!(
            Dense::from_bytes(b"OXVG").map(|_| ()),
            Err(StoredError::NotAGrid)
        );
        let even = Dense::filled(frame, 2.5f32).unwrap();
        let back = Dense::from_bytes(&even.to_bytes()).unwrap();
        assert!(back.values().iter().all(|v| *v == 2.5));
    }
}
