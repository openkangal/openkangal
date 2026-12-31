// SPDX-License-Identifier: AGPL-3.0-or-later
//! The greatest thickness of a member. Around every free voxel lies a ring
//! (in space the shell of a ball); a twentieth of it must be empty, so no
//! member is thicker than a length tied to the ring (Guest, "Imposing maximum
//! length scale in topology optimization", 2009; the ring, the square and the
//! mean of all places follow Fernández and others, "Imposing minimum and
//! maximum member size, minimum cavity size, and minimum separation distance",
//! 2020). What lies outside the space is empty, as air is.

use crate::problem::{Cell, Shape};
use kangal_voxel::{threads, Frame};

/// The part of a ring that is empty.
const EMPTY: f64 = 0.05;
/// The outer radius of the ring for a greatest thickness of 1: a slab of
/// thickness 1 leaves the twentieth empty. In a sheet of one layer the
/// ring is flat.
const RADIUS: f64 = 0.607;
const RADIUS_FLAT: f64 = 0.556;
/// The inner radius over the outer one.
const INNER: f64 = 0.5;
/// The power of the mean over all places.
const POWER: f64 = 100.0;

/// Sums over a ring of voxels around each.
struct Ring {
    dims: [usize; 3],
    /// Steps in y and z, how far the ring reaches along x, and how far
    /// the hole in it does (-1: no hole there).
    rows: Vec<([isize; 2], isize, isize)>,
    count: f64,
}

impl Ring {
    /// The voxels farther than `inner` and at most `outer` away, in voxels;
    /// none is taken out with a negative `inner`.
    fn new(dims: [usize; 3], inner: f64, outer: f64) -> Ring {
        let reach = outer.floor() as isize;
        let flat = [1, 2].map(|a| dims[a] == 1);
        let steps = |a: usize| if flat[a] { 0..=0 } else { -reach..=reach };
        let along = |r: f64, off: f64| match r * r - off {
            left if r >= 0.0 && left >= 0.0 => left.sqrt().floor() as isize,
            _ => -1,
        };
        let mut rows = Vec::new();
        let mut count = 0;
        for dz in steps(1) {
            for dy in steps(0) {
                let off = (dy * dy + dz * dz) as f64;
                let (mut far, near) = (along(outer, off), along(inner, off));
                if dims[0] == 1 {
                    far = far.min(0);
                }
                let near = near.min(far);
                if far > near {
                    rows.push(([dy, dz], far, near));
                    count += 2 * (far - near) - isize::from(near < 0);
                }
            }
        }
        Ring {
            dims,
            rows,
            count: count as f64,
        }
    }

    /// The sum around every voxel; the map is symmetric.
    fn sum(&self, values: &[f64]) -> Vec<f64> {
        let [nx, ny, nz] = self.dims;
        // Sums from the start of each row, one more than there are voxels.
        let mut whole = Vec::with_capacity((nx + 1) * ny * nz);
        for row in values.chunks_exact(nx) {
            let mut sum = 0.0;
            whole.push(sum);
            for v in row {
                sum += v;
                whole.push(sum);
            }
        }
        let mut out = vec![0f64; values.len()];
        threads::pieces(&mut out, nx, |row, out| {
            let (j, k) = (row % ny, row / ny);
            for ([dy, dz], far, near) in &self.rows {
                let (y, z) = (j as isize + dy, k as isize + dz);
                if y < 0 || z < 0 || y >= ny as isize || z >= nz as isize {
                    continue;
                }
                let line = &whole[(nx + 1) * (y as usize + ny * z as usize)..][..nx + 1];
                let within = |i: usize, reach: isize| {
                    let to = (i as isize + reach + 1).clamp(0, nx as isize);
                    let from = (i as isize - reach).clamp(0, nx as isize);
                    line[to as usize] - line[from as usize]
                };
                for (i, o) in out.iter_mut().enumerate() {
                    *o += within(i, *far);
                    if *near >= 0 {
                        *o -= within(i, *near);
                    }
                }
            }
        });
        out
    }
}

pub(crate) struct Widest {
    ring: Ring,
    /// A ball somewhat larger than the greatest thickness.
    ball: Ring,
    there: Vec<bool>,
    /// The places looked at.
    looked: Vec<bool>,
}

/// How far the thickest place passes the limit, as a part of it, and the
/// derivatives by the densities.
pub(crate) struct Thick {
    pub value: f64,
    pub by_density: Vec<f32>,
}

impl Widest {
    pub fn new(frame: &Frame, cells: &[Cell], shape: &Shape) -> Option<Widest> {
        let most = shape.widest? / frame.cell;
        let is_flat = frame.dims.contains(&1);
        let outer = most * if is_flat { RADIUS_FLAT } else { RADIUS };
        let ring = Ring::new(frame.dims, INNER * outer, outer);
        // What stays anyway can be as thick as it likes.
        let kept = cells.iter().map(|c| f64::from(u8::from(*c == Cell::Kept)));
        let kept = ring.sum(&kept.collect::<Vec<f64>>());
        let looked = cells.iter().zip(&kept);
        let looked = looked.map(|(c, k)| *c == Cell::Free && *k < 0.5 * ring.count);
        Some(Widest {
            looked: looked.collect(),
            there: cells.iter().map(|c| *c != Cell::Empty).collect(),
            ball: Ring::new(frame.dims, -1.0, 0.5 * (most + 1.0)),
            ring,
        })
    }

    /// How full the ring around each place looked at is.
    fn shares(&self, density: &[f32]) -> Vec<f64> {
        let full = density.iter().zip(&self.there).map(|(d, t)| match t {
            true => 1.0 - (1.0 - f64::from(*d)).powi(2),
            false => 0.0,
        });
        let share = self.ring.sum(&full.collect::<Vec<f64>>());
        let own = |(s, l): (&f64, &bool)| if *l { s / self.ring.count } else { 0.0 };
        share.iter().zip(&self.looked).map(own).collect()
    }

    /// The largest of the shares, and the mean of the powers of the others over
    /// it.
    fn mean(&self, share: &[f64]) -> (f64, f64) {
        let largest = share.iter().copied().fold(0.0, kangal_field::larger);
        let count = self.count();
        let powers = share.iter().map(|s| (s / largest).powf(POWER));
        (largest, powers.sum::<f64>() / count)
    }

    fn count(&self) -> f64 {
        self.looked.iter().filter(|l| **l).count().max(1) as f64
    }

    pub fn read(&self, density: &[f32]) -> Thick {
        let share = self.shares(density);
        let (largest, mean) = self.mean(&share);
        let limit = 1.0 - EMPTY;
        let value = largest / limit - 1.0;
        if largest <= 0.0 {
            return Thick {
                value,
                by_density: vec![0.0; density.len()],
            };
        }
        // The mean hides a few full places among many; its slopes are scaled
        // so that it stands for the largest.
        let turn = 1.0 / (mean * limit * self.count() * self.ring.count);
        let pull = share.iter().map(|s| (s / largest).powf(POWER - 1.0));
        let pull = self.ring.sum(&pull.collect::<Vec<f64>>());
        let slope = density.iter().zip(&self.there).zip(&pull);
        let slope = slope.map(|((d, t), p)| match t {
            true => (turn * p * 2.0 * (1.0 - f64::from(*d))) as f32,
            false => 0.0,
        });
        Thick {
            value,
            by_density: slope.collect(),
        }
    }

    /// The mean that stands for the largest share.
    #[cfg(test)]
    pub fn joined(&self, density: &[f32]) -> f64 {
        let (largest, mean) = self.mean(&self.shares(density));
        largest * mean.powf(1.0 / POWER)
    }

    /// The part of the free material that lies in balls larger than the
    /// greatest thickness.
    pub fn too_thick(&self, density: &[f32]) -> f64 {
        let solid = density.iter().zip(&self.there);
        let solid: Vec<bool> = solid.map(|(d, t)| *t && *d > 0.5).collect();
        let number =
            |v: &[bool]| -> Vec<f64> { v.iter().map(|b| f64::from(u8::from(*b))).collect() };
        let middles = self.ball.sum(&number(&solid));
        let middles = middles.iter().zip(&self.looked);
        let middles: Vec<bool> = middles
            .map(|(s, l)| *l && *s > self.ball.count - 0.5)
            .collect();
        let covered = self.ball.sum(&number(&middles));
        let own = solid.iter().zip(&self.looked).zip(&covered);
        let own = own.filter(|((s, l), _)| **s && **l);
        let (all, thick) = own.fold((0usize, 0usize), |n, (_, c)| {
            (n.0 + 1, n.1 + usize::from(*c > 0.5))
        });
        thick as f64 / all.max(1) as f64
    }
}
