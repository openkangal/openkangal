// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copies about an axis. The first sector has the numbers; every other voxel
//! reads them at the place it comes to when its sector is turned into the
//! first, between the eight voxels there. The derivatives go back by the
//! transpose.

use crate::problem::Cell;
use glam::DVec3;
use kangal_voxel::Frame;
use std::f64::consts::TAU;

use super::samples::around;

/// How a place is turned into the first sector.
struct Sector {
    axis: usize,
    through: DVec3,
    /// Of one copy, rad.
    angle: f64,
    folded: bool,
}

impl Sector {
    fn first(&self, p: DVec3) -> DVec3 {
        let (u, v) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
        let arm = p - self.through;
        let away = arm[u].hypot(arm[v]);
        let mut a = arm[v].atan2(arm[u]).rem_euclid(TAU).rem_euclid(self.angle);
        // Just before a full turn is rounding, not the other end.
        if self.angle - a < 1e-9 {
            a = 0.0;
        }
        if self.folded && a > 0.5 * self.angle {
            a = self.angle - a;
        }
        let mut out = p;
        out[u] = self.through[u] + away * a.cos();
        out[v] = self.through[v] + away * a.sin();
        out
    }
}

pub(crate) struct Turned {
    /// Where the numbers each voxel reads end.
    ends: Vec<u32>,
    reads: Vec<(u32, f32)>,
}

impl Turned {
    pub fn new(
        frame: &Frame,
        cells: &[Cell],
        (axis, through): (usize, [f64; 3]),
        count: usize,
        folded: bool,
    ) -> Turned {
        let sector = Sector {
            axis,
            through: through.into(),
            angle: TAU / count as f64,
            folded,
        };
        let free = |e: &usize| cells[*e] == Cell::Free;
        // A neighbour in another sector is itself read in the first.
        let own = |n: usize| -> Option<usize> {
            let p = frame.centre(frame.cube(n));
            let first = sector.first(p);
            if first.distance(p) < 1e-6 * frame.cell {
                return Some(n);
            }
            let at = frame.local(first).round();
            let inside = (0..3).all(|a| at[a] >= 0.0 && at[a] < frame.dims[a] as f64);
            inside.then(|| frame.index([at.x as usize, at.y as usize, at.z as usize]))
        };
        let mut out = Turned {
            ends: Vec::with_capacity(cells.len()),
            reads: Vec::new(),
        };
        let mut row: Vec<(usize, f64)> = Vec::with_capacity(8);
        for e in 0..cells.len() {
            row.clear();
            if free(&e) {
                let at = frame.local(sector.first(frame.centre(frame.cube(e))));
                let near = around(frame.dims, at);
                row.extend(near.filter_map(|(n, w)| Some((own(n).filter(free)?, w))));
            }
            let whole: f64 = row.iter().map(|r| r.1).sum();
            if whole > 0.0 {
                let all = row.iter().map(|(n, w)| (*n as u32, (w / whole) as f32));
                out.reads.extend(all);
            } else {
                out.reads.push((e as u32, 1.0));
            }
            out.ends.push(out.reads.len() as u32);
        }
        out
    }

    fn rows(&self) -> impl Iterator<Item = &[(u32, f32)]> {
        let mut from = 0;
        self.ends.iter().map(move |end| {
            let row = &self.reads[from..*end as usize];
            from = *end as usize;
            row
        })
    }

    pub fn copied(&self, x: &[f32]) -> Vec<f32> {
        let read = |row: &[(u32, f32)]| -> f32 {
            let all = row.iter().map(|(n, w)| w * x[*n as usize]);
            all.sum()
        };
        self.rows().map(read).collect()
    }

    /// The transpose of [`Turned::copied`].
    pub fn back(&self, slope: &[f32]) -> Vec<f32> {
        let mut out = vec![0f32; slope.len()];
        for (row, s) in self.rows().zip(slope) {
            for (n, w) in row {
                out[*n as usize] += w * s;
            }
        }
        out
    }
}
