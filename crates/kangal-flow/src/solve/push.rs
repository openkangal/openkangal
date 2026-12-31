// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces on every cubic metre, brought into balance with the pressure.
//!
//! A filter or a fan ends within a few cells. The pressure in a cell is felt
//! as the mean of its faces, so a force that jumps from cell to cell has to be
//! taken as such a mean too: then still fluid under any force stays still, and
//! the flow through a filter is even (Mencinger & Zun 2007).

use crate::scheme::Cells;
use glam::DVec3;

pub(crate) struct Push {
    /// In each cell, as its faces feel it, N/m³.
    pub cell: Vec<DVec3>,
    /// The rise of pressure that balances the force from the first cell of a
    /// face to the second, Pa.
    pub rise: Vec<f64>,
    /// From the cell to a piece of the boundary.
    pub rise_out: Vec<f64>,
}

impl Push {
    /// `force`: N/m³ in each cell.
    pub fn new(cells: &Cells, force: &[DVec3]) -> Push {
        let mut cell = vec![DVec3::ZERO; force.len()];
        let mut rise = Vec::with_capacity(cells.faces.len());
        for (i, a, b, s) in cells.inner() {
            let f = &cells.faces[i];
            let there = cells.to_first(i, force[b]);
            let whole = force[a].dot(f.start) - there.dot(f.end);
            let side = (force[a].dot(s.shift_from), there.dot(s.shift_to));
            let from = side.0 * (1.0 - s.second) + (whole + side.1) * s.second;
            cell[a] += f.area * from;
            cell[b] -= cells.to_second(i, f.area * (from - whole));
            rise.push(whole);
        }
        let rise_out: Vec<f64> = (cells.bounds.iter())
            .map(|b| force[b.cell as usize].dot(b.offset))
            .collect();
        for (b, r) in cells.bounds.iter().zip(&rise_out) {
            cell[b.cell as usize] += b.area * *r;
        }
        for (c, v) in cell.iter_mut().zip(cells.volume) {
            *c /= *v;
        }
        Push {
            cell,
            rise,
            rise_out,
        }
    }
}
