// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block of cells in rows, bent by a map: for checks of the solver without
//! the cutting of cells, and for simple rooms.

use super::{Bound, Face, Mesh};
use crate::Place;
use glam::DVec3;

/// `count` cells along each direction; `map` takes a place in the unit cube
/// to the room, right-handed. Along a `joined` direction the last cell is the
/// neighbour of the first: a ring, or a flow that repeats. The other sides are
/// `Place::Side(0..6)`.
pub fn blocks(count: [usize; 3], joined: [bool; 3], map: impl Fn(DVec3) -> DVec3) -> Mesh {
    let grid = Block { count, map };
    let mut mesh = Mesh::default();
    for cell in grid.cells() {
        let (volume, centre) = grid.volume(cell);
        mesh.volume.push(volume);
        mesh.centre.push(centre);
    }
    mesh.fluid = mesh.volume.len();
    for cell in grid.cells() {
        let me = grid.index(cell);
        for axis in 0..3 {
            let (low, high) = (grid.side(cell, axis, 0), grid.side(cell, axis, 1));
            let last = cell[axis] + 1 == count[axis];
            if last && !joined[axis] {
                mesh.bounds.push(Bound {
                    cell: me,
                    place: Place::Side(2 * axis as u8 + 1),
                    area: high.0,
                    offset: high.1 - mesh.centre[me as usize],
                });
            } else {
                let mut next = cell;
                next[axis] = (cell[axis] + 1) % count[axis];
                let to = grid.index(next);
                mesh.faces.push(Face {
                    from: me,
                    to,
                    area: high.0,
                    start: high.1 - mesh.centre[me as usize],
                    end: grid.side(next, axis, 0).1 - mesh.centre[to as usize],
                });
            }
            if cell[axis] == 0 && !joined[axis] {
                mesh.bounds.push(Bound {
                    cell: me,
                    place: Place::Side(2 * axis as u8),
                    area: -low.0,
                    offset: low.1 - mesh.centre[me as usize],
                });
            }
        }
    }
    mesh
}

struct Block<M> {
    count: [usize; 3],
    map: M,
}

impl<M: Fn(DVec3) -> DVec3> Block<M> {
    fn cells(&self) -> impl Iterator<Item = [usize; 3]> {
        let [nx, ny, nz] = self.count;
        (0..nx * ny * nz).map(move |c| [c % nx, c / nx % ny, c / (nx * ny)])
    }

    fn index(&self, c: [usize; 3]) -> u32 {
        (c[0] + self.count[0] * (c[1] + self.count[1] * c[2])) as u32
    }

    fn corner(&self, c: [usize; 3]) -> DVec3 {
        let part = |k: usize| c[k] as f64 / self.count[k] as f64;
        (self.map)(DVec3::new(part(0), part(1), part(2)))
    }

    /// Area towards higher numbers and centre of a side of a cell.
    fn side(&self, cell: [usize; 3], axis: usize, end: usize) -> (DVec3, DVec3) {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let at = |i: usize, j: usize| {
            let mut c = cell;
            c[axis] += end;
            c[a] += i;
            c[b] += j;
            self.corner(c)
        };
        let p = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
        let one = (p[1] - p[0]).cross(p[2] - p[0]) * 0.5;
        let two = (p[2] - p[0]).cross(p[3] - p[0]) * 0.5;
        let area = one + two;
        let unit = area.normalize();
        let (wa, wb) = (one.dot(unit), two.dot(unit));
        let centre = ((p[0] + p[1] + p[2]) * wa + (p[0] + p[2] + p[3]) * wb) / (3.0 * (wa + wb));
        (area, centre)
    }

    /// Volume and centre, from pyramids over the sides.
    fn volume(&self, cell: [usize; 3]) -> (f64, DVec3) {
        let sides: Vec<_> = (0..6)
            .map(|s| {
                let (area, centre) = self.side(cell, s / 2, s % 2);
                (if s % 2 == 0 { -area } else { area }, centre)
            })
            .collect();
        let top = sides.iter().map(|s| s.1).sum::<DVec3>() / 6.0;
        let (mut volume, mut moment) = (0.0, DVec3::ZERO);
        for (area, centre) in sides {
            let part = area.dot(centre - top) / 3.0;
            volume += part;
            moment += (centre * 0.75 + top * 0.25) * part;
        }
        (volume, moment / volume)
    }
}
