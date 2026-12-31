// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gradient in each cell by least squares: exact for a value that changes
//! evenly, whatever the shape of the cells.

use super::{spanned, Cells};
use crate::parallel;
use glam::{DMat3, DVec3};

/// Operations for one cell.
const WORK: usize = 100;

pub(crate) struct Gradient {
    pub(super) inverse: Vec<DMat3>,
    /// What each face and each piece of the boundary counts, with its direction;
    /// zero for pieces whose value is not known.
    pub(super) faces: Vec<DVec3>,
    pub(super) bounds: Vec<DVec3>,
}

/// The nearer a neighbour, the more it counts: with the third power of the
/// distance the bend of the value cancels between a near neighbour on one side
/// and a far one on the other, as beside a wall.
fn weight(d: DVec3) -> DVec3 {
    d / (d.length_squared() * d.length())
}

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// Gradients in one cell from its neighbours and those pieces of its boundary whose
/// value is told: where the others stand is asked of them.
pub(crate) struct Alone<'a> {
    cells: &'a Cells<'a>,
    cell: usize,
    inverse: DMat3,
}

impl<'a> Alone<'a> {
    pub fn new(cells: &'a Cells<'a>, cell: usize, told: impl Fn(usize) -> bool) -> Alone<'a> {
        if cells.crooked[cell] {
            return Alone {
                cells,
                cell,
                inverse: DMat3::ZERO,
            };
        }
        let near = (cells.skin.faces(cell)).map(|(k, second)| {
            let step = own(cells, k, second, cells.faces[k].step());
            (step, weight(step))
        });
        let ends = (cells.skin.bounds(cell).filter(|k| told(*k))).map(|k| {
            let step = cells.bounds[k].offset;
            (step, weight(step))
        });
        Alone {
            cells,
            cell,
            inverse: spanned::inverse(near.chain(ends)),
        }
    }

    /// `more`: how much larger the value is in the neighbour behind a face, asked with
    /// the face and whether the cell is its second; `ends`: at the pieces told.
    pub fn of(
        &self,
        more: impl Fn(usize, bool) -> f64,
        ends: impl Fn(usize) -> Option<f64>,
    ) -> DVec3 {
        let (cells, cell) = (self.cells, self.cell);
        let near = (cells.skin.faces(cell)).map(|(k, second)| {
            // Steps go from the first cell to the second.
            let step = own(cells, k, second, cells.faces[k].step());
            weight(step)
                * if second {
                    -more(k, true)
                } else {
                    more(k, false)
                }
        });
        let ends = (cells.skin.bounds(cell))
            .filter_map(|k| ends(k).map(|v| weight(cells.bounds[k].offset) * v));
        self.inverse * near.chain(ends).sum::<DVec3>()
    }
}

/// A vector at a face, given as the first cell sees it, as this cell does.
fn own(cells: &Cells, face: usize, second: bool, v: DVec3) -> DVec3 {
    if second {
        cells.to_second(face, v)
    } else {
        v
    }
}

impl Gradient {
    /// `known`: whether a piece of the boundary takes part with a value.
    pub fn new(cells: &Cells, known: Vec<bool>) -> Gradient {
        let faces: Vec<DVec3> = cells.faces.iter().map(|f| weight(f.step())).collect();
        let bounds: Vec<DVec3> = (cells.bounds.iter().zip(known))
            .map(|(b, known)| if known { weight(b.offset) } else { DVec3::ZERO })
            .collect();
        let inverse = parallel::collect(cells.count(), WORK, |i| {
            if cells.crooked[i] {
                return DMat3::ZERO;
            }
            let near = (cells.skin.faces(i)).map(|(k, second)| {
                let own = |v| own(cells, k, second, v);
                (own(cells.faces[k].step()), own(faces[k]))
            });
            let ends = (cells.skin.bounds(i)).map(|k| (cells.bounds[k].offset, bounds[k]));
            spanned::inverse(near.chain(ends))
        });
        Gradient {
            inverse,
            faces,
            bounds,
        }
    }

    /// `at`: the values on the boundary.
    pub fn of(&self, cells: &Cells, v: &[f64], at: &[f64]) -> Vec<DVec3> {
        parallel::collect(cells.count(), WORK, |i| {
            let near = (cells.skin.faces(i)).map(|(k, second)| {
                let f = &cells.faces[k];
                own(cells, k, second, self.faces[k]) * (v[f.to as usize] - v[f.from as usize])
            });
            let ends = (cells.skin.bounds(i)).map(|k| self.bounds[k] * (at[k] - v[i]));
            self.inverse[i] * near.chain(ends).sum::<DVec3>()
        })
    }

    /// The matrix that takes a step to the change of a vector along it.
    pub fn of_vector(&self, cells: &Cells, v: &[DVec3], at: &[DVec3]) -> Vec<DMat3> {
        parallel::collect(cells.count(), 3 * WORK, |i| {
            let near = (cells.skin.faces(i)).map(|(k, second)| {
                let f = &cells.faces[k];
                let own = |v| own(cells, k, second, v);
                let more = cells.to_first(k, v[f.to as usize]) - v[f.from as usize];
                outer(own(more), own(self.faces[k]))
            });
            let ends = (cells.skin.bounds(i)).map(|k| outer(at[k] - v[i], self.bounds[k]));
            near.chain(ends).fold(DMat3::ZERO, |a, b| a + b) * self.inverse[i]
        })
    }
}
