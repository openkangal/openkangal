// SPDX-License-Identifier: AGPL-3.0-or-later
//! Between a grid and the next coarser one: displacements by linear
//! interpolation, forces by its transpose.

use super::grid::Lattice;
use kangal_voxel::threads;

/// The step from a grid to one with half as many cubes along an axis. An
/// axis with one cube stays as it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub fine: Lattice,
    pub coarse: Lattice,
    /// Fine cubes in a coarse one along each axis: 1 or 2. The last coarse
    /// cube may reach past the fine grid; there is nothing there.
    pub factor: [usize; 3],
}

impl Step {
    /// `None` when no axis can be halved.
    pub fn from(fine: Lattice) -> Option<Step> {
        let factor = fine.cubes.map(|n| if n > 1 { 2 } else { 1 });
        if factor == [1; 3] {
            return None;
        }
        let coarse = Lattice {
            cubes: [0, 1, 2].map(|a| fine.cubes[a].div_ceil(factor[a])),
        };
        Some(Step {
            fine,
            coarse,
            factor,
        })
    }

    /// The coarse nodes a fine node hangs on along an axis, with weights.
    fn parents(&self, axis: usize, i: usize) -> [(usize, f32); 2] {
        if self.factor[axis] == 1 {
            [(i, 1.0), (i, 0.0)]
        } else if i % 2 == 0 {
            [(i / 2, 1.0), (i / 2, 0.0)]
        } else {
            [(i / 2, 0.5), (i / 2 + 1, 0.5)]
        }
    }

    /// The fine nodes that hang on a coarse node along an axis.
    fn children(&self, axis: usize, i: usize) -> [(usize, f32); 3] {
        let none = (0, 0.0);
        if self.factor[axis] == 1 {
            return [(i, 1.0), none, none];
        }
        let nodes = self.fine.nodes()[axis];
        let own = |at: usize, w: f32| if at < nodes { (at, w) } else { none };
        let before = if i > 0 { own(2 * i - 1, 0.5) } else { none };
        [before, own(2 * i, 1.0), own(2 * i + 1, 0.5)]
    }

    /// Adds the displacements `coarse` stands for to `fine`.
    pub fn add_up(&self, coarse: &[f32], fine: &mut [f32]) {
        let [nx, ny, _] = self.fine.nodes();
        let coarse_nx = self.coarse.nodes()[0];
        let halved = self.factor[0] == 2;
        threads::pieces(fine, 3 * nx * ny, |k, layer| {
            let mut line = vec![0f32; coarse_nx];
            for c in 0..3 {
                for j in 0..ny {
                    line.fill(0.0);
                    for (kk, wz) in self.parents(2, k) {
                        for (jj, wy) in self.parents(1, j) {
                            add(&mut line, coarse, self.coarse.row(jj, kk, c), wz * wy);
                        }
                    }
                    let own = &mut layer[nx * (c * ny + j)..][..nx];
                    for (i, o) in own.iter_mut().enumerate() {
                        *o += if !halved {
                            line[i]
                        } else if i % 2 == 0 {
                            line[i / 2]
                        } else {
                            0.5 * (line[i / 2] + line[i / 2 + 1])
                        };
                    }
                }
            }
        });
    }

    /// The forces on the coarse nodes that do the same work as `fine`.
    pub fn down(&self, fine: &[f32], coarse: &mut [f32]) {
        let [nx, ny, _] = self.coarse.nodes();
        let fine_nx = self.fine.nodes()[0];
        let halved = self.factor[0] == 2;
        threads::pieces(coarse, 3 * nx * ny, |k, layer| {
            let mut line = vec![0f32; fine_nx];
            for c in 0..3 {
                for j in 0..ny {
                    line.fill(0.0);
                    for (kk, wz) in self.children(2, k) {
                        for (jj, wy) in self.children(1, j) {
                            add(&mut line, fine, self.fine.row(jj, kk, c), wz * wy);
                        }
                    }
                    let own = &mut layer[nx * (c * ny + j)..][..nx];
                    let at = |i: usize| line.get(i).copied().unwrap_or(0.0);
                    for (i, o) in own.iter_mut().enumerate() {
                        *o = if !halved {
                            line[i]
                        } else {
                            let before = if i > 0 { at(2 * i - 1) } else { 0.0 };
                            at(2 * i) + 0.5 * (before + at(2 * i + 1))
                        };
                    }
                }
            }
        });
    }
}

/// `line += w · from[at..]`.
fn add(line: &mut [f32], from: &[f32], at: usize, w: f32) {
    if w != 0.0 {
        for (l, v) in line.iter_mut().zip(&from[at..]) {
            *l += w * v;
        }
    }
}
