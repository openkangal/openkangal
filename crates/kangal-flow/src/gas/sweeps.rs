// SPDX-License-Identifier: AGPL-3.0-or-later
//! The change of all cells together: each feels the change of its neighbours as
//! waves and friction carry it. Sweeps forwards and backwards, without a matrix
//! (after Yoon & Jameson 1988).

use super::point::{Five, Point};
use super::Gas;
use crate::parallel;
use crate::scheme::Cells;
use glam::{DMat3, DVec3};

/// Cells that are swept one after the other. Changes in other cells are not felt
/// within a round, so that the threads need not wait for each other.
const TOGETHER: usize = 8192;
/// Pairs of sweeps in a round. More of them let the rounds take longer steps.
const SWEEPS: usize = 4;

/// What the walls of a cell hold of the momentum square to them. In a thin cell it is far
/// more than what passes through, and along the walls nothing is held.
#[derive(Clone, Copy, Debug)]
pub(super) struct Walled {
    /// m³/s
    pub holds: DMat3,
    /// The same with the velocity of the walls, m⁴/s².
    pub moves: DVec3,
}

/// Holds nothing. Not derived: the default of a matrix is one, not zero.
impl Default for Walled {
    fn default() -> Walled {
        Walled {
            holds: DMat3::ZERO,
            moves: DVec3::ZERO,
        }
    }
}

impl Walled {
    /// Adds a wall that looks along `unit` and holds `holds` m³/s.
    pub fn add(&mut self, unit: DVec3, holds: f64, moves: DVec3) {
        let held = unit * holds;
        self.holds += DMat3::from_cols(held * unit.x, held * unit.y, held * unit.z);
        self.moves += held * moves.dot(unit);
    }
}

/// The state the change is looked for at.
pub(super) struct Sweep<'a> {
    pub cells: &'a Cells<'a>,
    pub gas: &'a Gas,
    pub now: &'a [Point],
    /// The velocity of each face.
    pub moves: &'a [DVec3],
    /// The fastest wave through each face with its friction, times the area, m³/s.
    pub waves: &'a [f64],
    /// What holds each cell, m³/s.
    pub holds: &'a [f64],
    pub walls: &'a [Walled],
}

impl Sweep<'_> {
    /// The change that takes away `off`, what each cell gets too much per second.
    pub fn change(&self, off: &[Five]) -> Vec<Five> {
        let mut out = vec![Five::default(); off.len()];
        parallel::pieces(&mut out, TOGETHER, 1500 * SWEEPS, |first, change| {
            let count = change.len();
            let mut settle = |i: usize| {
                let near = self.near(first, i, change);
                change[i] = self.lets(first + i, off[first + i] - near);
            };
            for _ in 0..SWEEPS {
                (0..count).for_each(&mut settle);
                (0..count).rev().for_each(&mut settle);
            }
        });
        out
    }

    /// The change that lets `off` leave a cell.
    fn lets(&self, i: usize, off: Five) -> Five {
        let mut change = off * (1.0 / self.holds[i]);
        let walls = &self.walls[i];
        if walls.holds != DMat3::ZERO {
            let all = DMat3::from_diagonal(DVec3::splat(self.holds[i])) + walls.holds;
            change.momentum = all.inverse() * (off.momentum + walls.moves * change.mass);
        }
        change
    }

    /// What the changes of the neighbours let leave the cell.
    fn near(&self, first: usize, i: usize, change: &[Five]) -> Five {
        let mut sum = Five::default();
        for (k, second) in self.cells.skin.faces(first + i) {
            let f = &self.cells.faces[k];
            let other = if second { f.from } else { f.to } as usize;
            let Some(j) = other.checked_sub(first) else {
                continue;
            };
            if j >= change.len() || change[j] == Five::default() {
                continue;
            }
            // Looked at where the neighbour stands, then brought here.
            let area = if second {
                -f.area
            } else {
                self.cells.to_second(k, f.area)
            };
            let moves = if second {
                self.moves[k]
            } else {
                self.cells.to_second(k, self.moves[k])
            };
            let passes = self.more(&self.now[other], change[j], area, moves.dot(area))
                - change[j] * self.waves[k];
            let here = |v| {
                if second {
                    self.cells.to_second(k, v)
                } else {
                    self.cells.to_first(k, v)
                }
            };
            sum += passes.turned(here) * 0.5;
        }
        sum
    }

    /// How much more passes an area when a cell changes.
    fn more(&self, q: &Point, change: Five, area: DVec3, swept: f64) -> Five {
        let held = q.held(self.gas) + change;
        if held.mass <= 0.0 {
            return Five::default();
        }
        Point::of(held, self.gas).passes(self.gas, area, swept) - q.passes(self.gas, area, swept)
    }
}
