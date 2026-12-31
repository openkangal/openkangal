// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which parcels are near each other, kept as long as none has moved far, and
//! which walls each one feels.

use super::kernel::Kernel;
use crate::grid::Grid;
use crate::parallel;
use crate::walls::{Pose, Wall, WallGrid, LIQUID};
use glam::DVec3;

/// So many walls a parcel feels at a time.
pub(super) const PLACES: usize = 4;

/// A wall beside a parcel, as a filled half space.
#[derive(Clone, Copy, Debug)]
pub(super) struct Side {
    pub wall: u16,
    pub triangle: u32,
    pub foot: DVec3,
    /// To the parcel.
    pub normal: DVec3,
    pub distance: f64,
}

pub(super) type Sides = [Option<Side>; PLACES];

/// The neighbours of all parcels.
#[derive(Clone, Debug, Default)]
pub(super) struct Neighbours {
    pub starts: Vec<u32>,
    pub near: Vec<u32>,
    built: Vec<DVec3>,
    spare: f64,
}

impl Neighbours {
    pub fn new(at: &[DVec3], reach: f64, spare: f64, threads: usize) -> Neighbours {
        let far = reach + spare;
        let grid = Grid::new(at, 0.5 * far);
        let piece = at.len().div_ceil(threads.max(1)).max(1);
        let mut rows: Vec<(Vec<u32>, Vec<u32>)> =
            vec![Default::default(); at.len().div_ceil(piece)];
        parallel::each(threads, &mut rows, |k, (ends, near)| {
            for i in k * piece..((k + 1) * piece).min(at.len()) {
                let first = near.len();
                grid.near(at[i], far, |j| {
                    let apart = at[j as usize].distance_squared(at[i]);
                    if apart < far * far && j as usize != i {
                        near.push(j);
                    }
                });
                near[first..].sort_unstable();
                ends.push(near.len() as u32);
            }
        });
        let mut out = Neighbours {
            starts: vec![0],
            near: Vec::new(),
            built: at.to_vec(),
            spare,
        };
        for (ends, near) in rows {
            let first = out.near.len() as u32;
            out.starts.extend(ends.iter().map(|e| first + e));
            out.near.extend(near);
        }
        out
    }

    pub fn of(&self, i: usize) -> &[u32] {
        &self.near[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    pub fn is_old(&self, at: &[DVec3]) -> bool {
        let far = 0.25 * self.spare * self.spare;
        let moved = |(p, b): (&DVec3, &DVec3)| p.distance_squared(*b) > far;
        self.built.len() != at.len() || at.iter().zip(&self.built).any(moved)
    }
}

/// The walls now.
pub(super) struct Around<'a> {
    pub walls: &'a [Wall],
    pub grids: &'a [WallGrid],
    pub poses: &'a [Pose],
    pub time: f64,
}

impl Around<'_> {
    /// The walls the parcel at `p` feels.
    pub fn sides(&self, p: DVec3, kernel: &Kernel) -> Sides {
        let mut out = [None; PLACES];
        let mut count = 0;
        let mut touches = Vec::new();
        for (w, wall) in self.walls.iter().enumerate() {
            if !wall.is_there(self.time) {
                continue;
            }
            let pose = &self.poses[w];
            self.grids[w].touches(pose.back(p), kernel.reach(), LIQUID, &mut touches);
            for t in &touches {
                if count == PLACES {
                    return out;
                }
                out[count] = Some(Side {
                    wall: w as u16,
                    triangle: t.triangle,
                    foot: pose.out(t.foot),
                    normal: pose.turn * t.normal,
                    distance: t.distance,
                });
                count += 1;
            }
        }
        out
    }
}

/// Is there a wall between the parcels at `a` and `b`? Each lies behind a
/// wall of the other one: the two sides of a thin plate.
pub(super) fn parted(a: DVec3, of_a: &Sides, b: DVec3, of_b: &Sides) -> bool {
    let behind = |p: DVec3, sides: &Sides| {
        let mut all = sides.iter().flatten();
        all.any(|s| (p - s.foot).dot(s.normal) < 0.0)
    };
    behind(b, of_a) && behind(a, of_b)
}
