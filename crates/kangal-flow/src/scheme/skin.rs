// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which faces and pieces of the boundary each cell has: with it a loop over the
//! cells gathers what the faces hold, on any number of threads.

use crate::mesh::{Bound, Face};

/// The numbers that belong to each cell, one after the other.
struct Rows {
    start: Vec<u32>,
    numbers: Vec<u32>,
}

impl Rows {
    /// `of`: the cell of each number, in turn.
    fn new(cells: usize, of: impl Iterator<Item = u32> + Clone) -> Rows {
        let mut start = vec![0u32; cells + 1];
        for c in of.clone() {
            start[c as usize + 1] += 1;
        }
        for c in 0..cells {
            start[c + 1] += start[c];
        }
        let mut next = start.clone();
        let mut numbers = vec![0; start[cells] as usize];
        for (k, c) in of.enumerate() {
            numbers[next[c as usize] as usize] = k as u32;
            next[c as usize] += 1;
        }
        Rows { start, numbers }
    }

    fn of(&self, cell: usize) -> &[u32] {
        &self.numbers[self.start[cell] as usize..self.start[cell + 1] as usize]
    }
}

pub(crate) struct Skin {
    /// Twice the number of the face, and one more where the cell is its second.
    faces: Rows,
    bounds: Rows,
}

impl Skin {
    pub fn new(cells: usize, faces: &[Face], bounds: &[Bound]) -> Skin {
        Skin {
            faces: Rows::new(cells, faces.iter().flat_map(|f| [f.from, f.to])),
            bounds: Rows::new(cells, bounds.iter().map(|b| b.cell)),
        }
    }

    /// The faces of a cell, each with whether the cell is its second.
    pub fn faces(&self, cell: usize) -> impl Iterator<Item = (usize, bool)> + '_ {
        (self.faces.of(cell).iter()).map(|k| ((k / 2) as usize, k % 2 == 1))
    }

    pub fn bounds(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        self.bounds.of(cell).iter().map(|k| *k as usize)
    }
}
