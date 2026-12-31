// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which parts of a field are left far beyond the round side of the room.
//! Design: `docs/design/electro.md`, "The open outside".
//!
//! Beyond a ball the potential is a sum of parts `1/r^(l+1)`, beyond a column
//! of parts `1/r^m`. A flat side through the middle takes some of them out:
//! where the field runs along it the potential is the same on both sides of
//! it, where the field stands on it the potential changes its sign.

use crate::{small, ElectroMesh, Outside, WallEdge, ROUND};
use kangal_field::vec3::{sub, V3};
use std::collections::BTreeSet;

/// What the flat sides through the middle of the room do to the field, by the
/// axis each stands on.
pub(crate) struct Parity([Option<WallEdge>; 3]);

impl Parity {
    pub fn of(mesh: &ElectroMesh, outside: &Outside) -> Parity {
        let mut walls = [None; 3];
        for f in mesh.outer.iter().filter(|f| f.side != ROUND) {
            let axis = usize::from(f.side) / 2;
            // The ends of a column do not cut its circle.
            if outside.free[axis] {
                walls[axis] = Some(outside.walls[usize::from(f.side)]);
            }
        }
        Parity(walls)
    }

    /// Is a pattern left that changes its sign (`odd`) or not at the middle of
    /// an axis?
    pub fn allows(&self, axis: usize, odd: bool) -> bool {
        self.0[axis].is_none_or(|w| odd == (w == WallEdge::Across))
    }
}

/// The lowest two orders the flat sides of the room leave, 0 being the part
/// of a net charge.
pub(crate) fn orders(mesh: &ElectroMesh, outside: &Outside) -> [usize; 2] {
    let walls = Parity::of(mesh, outside).0;
    let flat = walls.iter().flatten();
    let first = flat.clone().filter(|w| **w == WallEdge::Across).count();
    // Along an axis without a side both kinds are left.
    let step = if flat.count() == outside.dimensions() {
        2
    } else {
        1
    };
    [first, first + step]
}

/// The lowest order of a field without a net charge.
pub(crate) fn lowest(mesh: &ElectroMesh, outside: &Outside) -> usize {
    let [first, second] = orders(mesh, outside);
    if first == 0 {
        second
    } else {
        first
    }
}

/// The axis along which a room between two flat sides is not round.
pub(crate) fn column(outside: &Outside) -> Option<usize> {
    let one = outside.dimensions() == 2;
    one.then(|| outside.free.iter().position(|f| !f))?
}

/// The middle of the round side: on the flat sides of the room, else that of
/// the ball, around a column the circle, nearest to its nodes. `None` when they
/// lie on none.
pub(crate) fn middle(mesh: &ElectroMesh, outside: &Outside) -> Option<V3> {
    let axis = column(outside);
    let mut known = [None; 3];
    if let Some(axis) = axis {
        known[axis] = Some(0.0);
    }
    for f in mesh.outer.iter().filter(|f| f.side != ROUND) {
        let across = usize::from(f.side) / 2;
        if Some(across) != axis {
            known[across] = Some(mesh.nodes[f.nodes[0] as usize][across]);
        }
    }
    let mut out = known.map(|k| k.unwrap_or(0.0));
    let open: Vec<usize> = (0..3).filter(|k| known[*k].is_none()).collect();
    let round = mesh.outer.iter().filter(|f| f.side == ROUND);
    let nodes: BTreeSet<u32> = round.flat_map(|f| f.nodes).collect();
    // `2 c p + k = p²` with p from the known middles on.
    let count = open.len() + 1;
    let (mut a, mut b) = (vec![vec![0.0; count]; count], vec![0.0; count]);
    for v in nodes {
        let p = sub(mesh.nodes[v as usize], out);
        let square = (0..3).filter(|k| Some(*k) != axis).map(|k| p[k] * p[k]);
        let square: f64 = square.sum();
        let mut row: Vec<f64> = open.iter().map(|k| 2.0 * p[*k]).collect();
        row.push(1.0);
        for i in 0..count {
            b[i] += row[i] * square;
            (0..count).for_each(|j| a[i][j] += row[i] * row[j]);
        }
    }
    let found = small::solve(a, b)?;
    for (k, c) in open.iter().zip(found) {
        out[*k] = c;
    }
    Some(out)
}
