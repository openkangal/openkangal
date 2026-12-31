// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the velocity of a cell may be carried on by its gradient.
//!
//! Beside a wall the flow changes within one thin cell. The gradient there is laid through
//! values that no straight change joins, and it points along the wall as well as away from
//! it. Carried on by it, a cell faster than all around it gives away less than it
//! has and grows faster from round to round. So the gradient counts only as far as what it
//! says at the faces is found around the cell (Barth and Jespersen), with the smooth end of
//! Michalak and Ollivier-Gooch, so that the rounds settle.

use super::edges::{Edges, Meets};
use super::state::State;
use crate::parallel;
use crate::scheme::Cells;
use glam::{DMat3, DVec3};

/// Differences below this part of the speed around a cell are left as they are: else the
/// last small changes would switch the parts to and fro and the rounds not end.
pub(super) const LITTLE: f64 = 0.02;
/// Of the way to the new parts in one round.
const FOLLOW: f64 = 0.3;
/// Where the way to the faces fits this often into what is found, all of the gradient
/// counts. In an even flow it fits twice.
pub(super) const ENOUGH: f64 = 1.5;

/// Where the gradient is held, and how much.
#[derive(Clone, Copy)]
pub(crate) struct Reach {
    /// So many times as far as anything around the cell lies, it may lead.
    pub(super) further: f64,
    /// Only in cells at walls.
    pub(super) at_walls: bool,
    /// Changes of the pressure below this part of the largest one around the cell are left.
    pub(super) little: f64,
}

impl Reach {
    /// What a turbulent flow carries is all taken from upstream, without the straight mean
    /// that holds a swing back: behind the edge of a blade it would lead too far as well.
    pub const TURBULENT: Reach = Reach {
        further: 1.0,
        at_walls: false,
        little: LITTLE,
    };
    /// Friction smooths a laminar flow, and its order in the size of the cells is to stay:
    /// only what leads far astray at a wall is held. A pressure that is largest within a
    /// cell is no fault, one that rises by more than all that is found around it is.
    pub const LAMINAR: Reach = Reach {
        further: 3.0,
        at_walls: true,
        little: 0.5,
    };
}

/// The part of the gradient `turn` that counts in each cell.
pub(crate) fn parts(
    cells: &Cells,
    edges: &Edges,
    s: &State,
    turn: &[DMat3],
    reach: Reach,
) -> Vec<f64> {
    parallel::collect(cells.count(), 200, |i| {
        let mut ends = cells.skin.bounds(i);
        if !reach.at_walls || ends.any(|k| matches!(edges.meets[k], Meets::Wall(_))) {
            part(cells, s, &turn[i], i, reach.further)
        } else {
            1.0
        }
    })
}

/// Goes some of the way from the parts of the round before to the new ones: taken at once,
/// the parts of a few cells would swing between two values for ever.
pub(super) fn follow(parts: &mut Vec<f64>, new: Vec<f64>) {
    if parts.len() != new.len() {
        *parts = new;
        return;
    }
    (parts.iter_mut().zip(new)).for_each(|(p, new)| *p += FOLLOW * (new - *p));
}

/// Leaves these parts of the gradients; empty: all.
pub(crate) fn hold(slope: &mut [DVec3], parts: &[f64]) {
    (slope.iter_mut().zip(parts)).for_each(|(s, part)| *s *= *part);
}

/// The same for the gradient of the pressure, in cells at walls. In a thin gap the
/// neighbours of a cell lie beside it, hardly one over or under it. Is the pressure in the
/// cell a little higher than theirs, the gradient may still say that it rises steeply across
/// the gap; and as nothing flows that way, no balance of mass takes back what this push does.
pub(crate) fn pressed(
    cells: &Cells,
    edges: &Edges,
    p: &[f64],
    slope: &[DVec3],
    reach: Reach,
) -> Vec<f64> {
    parallel::collect(cells.count(), 200, |i| {
        let mut ends = cells.skin.bounds(i);
        if !ends.any(|k| matches!(edges.meets[k], Meets::Wall(_))) {
            return 1.0;
        }
        let around = || {
            cells.skin.faces(i).map(|(k, second)| {
                let f = &cells.faces[k];
                let there = if second { f.from } else { f.to };
                DVec3::X * (p[there as usize] - p[i])
            })
        };
        let widest = around().fold(0.0, |m: f64, d| m.max(d.x.abs()));
        fits(
            cells,
            i,
            around,
            |way| DVec3::X * slope[i].dot(way),
            reach.little * widest,
            reach.further,
        )
    })
}

fn part(cells: &Cells, s: &State, turn: &DMat3, cell: usize, further: f64) -> f64 {
    let own = s.u[cell];
    let around = || {
        let near = cells.skin.faces(cell).map(|(k, second)| {
            let f = &cells.faces[k];
            if second {
                cells.to_second(k, s.u[f.from as usize])
            } else {
                cells.to_first(k, s.u[f.to as usize])
            }
        });
        near.chain(cells.skin.bounds(cell).map(|k| s.u_at[k]))
    };
    let fastest = around().fold(own.length(), |m, u| m.max(u.length()));
    fits(
        cells,
        cell,
        || around().map(|u| u - own),
        |way| *turn * way,
        LITTLE * fastest,
        further,
    )
}

/// `around`: by how much the value differs beside the cell; `on`: by how much after a step
/// from its middle, says the gradient; `little`: differences below it are left.
fn fits<T: Iterator<Item = DVec3>>(
    cells: &Cells,
    cell: usize,
    around: impl Fn() -> T,
    on: impl Fn(DVec3) -> DVec3,
    little: f64,
    further: f64,
) -> f64 {
    let little = little * little + f64::MIN_POSITIVE;
    (cells.skin.faces(cell))
        .map(|(k, second)| {
            let f = &cells.faces[k];
            let way = if second {
                cells.to_second(k, f.end)
            } else {
                f.start
            };
            let on = on(way);
            let found = around().fold(0.0, |m: f64, d| m.max(d.dot(on)));
            smooth((further * found + ENOUGH * little) / (on.length_squared() + little))
        })
        .fold(1.0, f64::min)
}

/// All from [`ENOUGH`] on, and there without a bend; for small ones the number itself.
fn smooth(fits: f64) -> f64 {
    if fits >= ENOUGH {
        1.0
    } else {
        fits - 4.0 / 27.0 * fits.powi(3)
    }
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
