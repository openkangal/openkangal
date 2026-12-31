// SPDX-License-Identifier: AGPL-3.0-or-later
//! The distance of every cell to the nearest wall, handed on from cell to
//! cell: each asks for the pieces of wall that are nearest to its neighbours.

use crate::scheme::Cells;
use glam::DVec3;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// `walls`: which pieces of the boundary are walls. Without any, all cells are
/// as far away as the region is large. With the piece that is nearest, if there is one.
pub(crate) fn away(cells: &Cells, walls: &[bool]) -> Vec<(f64, u32)> {
    let to = |piece: u32, p: DVec3| {
        let (b, s) = (&cells.bounds[piece as usize], &cells.bound[piece as usize]);
        let from = p - cells.centre[b.cell as usize] - b.offset;
        let square = from.dot(s.unit).abs();
        // The piece as a disc of its size.
        let beside = ((from - s.unit * from.dot(s.unit)).length() - 0.56 * s.size.sqrt()).max(0.0);
        square.hypot(beside)
    };
    let beside = beside(cells);
    let mut best = vec![Nearest::default(); cells.count()];
    let mut heap = BinaryHeap::new();
    let key = |d: f64| d.to_bits();
    for (i, c, s) in cells.outer() {
        if walls[i] && s.apart < best[c].distance {
            best[c] = Nearest {
                distance: s.apart,
                piece: i as u32,
                turns: 0,
            };
            heap.push(Reverse((key(s.apart), c as u32)));
        }
    }
    while let Some(Reverse((d, c))) = heap.pop() {
        let now = best[c as usize];
        if key(now.distance) != d {
            continue;
        }
        for &(n, turn) in &beside[c as usize] {
            let turns = now.turns + turn;
            let distance = to(now.piece, cells.around(cells.centre[n as usize], turns));
            if distance < best[n as usize].distance {
                best[n as usize] = Nearest {
                    distance,
                    turns,
                    ..now
                };
                heap.push(Reverse((key(distance), n)));
            }
        }
    }
    let size = cells.volume.iter().sum::<f64>().cbrt();
    (best.iter().zip(cells.volume).enumerate())
        .map(|(i, (near, v))| {
            let d = near.distance;
            let d = if d.is_finite() {
                d.max(1e-3 * cells.flat.high(i, *v))
            } else {
                size
            };
            (d, near.piece)
        })
        .collect()
}

/// The piece of wall nearest to a cell, as far as is known.
#[derive(Clone, Copy)]
struct Nearest {
    distance: f64,
    piece: u32,
    /// How many sectors further than the piece the cell counts as.
    turns: i32,
}

impl Default for Nearest {
    fn default() -> Self {
        Nearest {
            distance: f64::INFINITY,
            piece: u32::MAX,
            turns: 0,
        }
    }
}

/// The neighbours of each cell, and by how many sectors the way there turns.
fn beside(cells: &Cells) -> Vec<Vec<(u32, i32)>> {
    let mut out = vec![Vec::new(); cells.count()];
    for (i, f) in cells.faces.iter().enumerate() {
        let turn = i32::from(cells.turns(i));
        // A neighbour across a repeating side is not near to these walls.
        let there = cells.around(cells.centre[f.to as usize], turn);
        let gap = there - cells.centre[f.from as usize] - f.step();
        if gap.length() < 1e-6 * f.step().length() {
            out[f.from as usize].push((f.to, turn));
            out[f.to as usize].push((f.from, -turn));
        }
    }
    out
}
