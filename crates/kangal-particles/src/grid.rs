// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which particles are near a place: a grid of cubes with the particles of
//! each. M. P. Allen, D. J. Tildesley, Computer Simulation of Liquids (2017),
//! "Cell structures and linked lists".

use crate::room::Room;
use glam::DVec3;

/// So many cubes for each particle at most, and so many in any case.
const SPARE: usize = 8;
const FEW: usize = 4096;

#[derive(Clone, Debug, Default)]
pub(crate) struct Grid {
    lo: DVec3,
    size: f64,
    counts: [usize; 3],
    /// The particles of cube `c` are `items[starts[c]..starts[c + 1]]`, rising.
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    /// With cubes of `size` or more; larger ones when the points lie far
    /// apart.
    pub fn new(points: &[DVec3], size: f64) -> Grid {
        if points.is_empty() {
            return Grid::default();
        }
        let room = Room::around(points.iter().copied());
        let most = (SPARE * points.len()).max(FEW) as f64;
        let cubes = |size: f64| (room.size() / size).floor() + 1.0;
        // Cubes of no size would never be few enough.
        let mut size = match size > 0.0 && size.is_finite() {
            true => size,
            false => room.size().max_element().max(1e-9),
        };
        while cubes(size).element_product() > most {
            size *= 1.26;
        }
        let counts = cubes(size).to_array().map(|n| (n as usize).max(1));
        let mut out = Grid {
            lo: room.lo,
            size,
            counts,
            starts: vec![0; counts.iter().product::<usize>() + 1],
            items: vec![0; points.len()],
        };
        let own: Vec<usize> = points.iter().map(|p| out.number(out.cube(*p))).collect();
        for c in &own {
            out.starts[c + 1] += 1;
        }
        for c in 1..out.starts.len() {
            out.starts[c] += out.starts[c - 1];
        }
        let mut next = out.starts.clone();
        for (i, c) in own.iter().enumerate() {
            out.items[next[*c] as usize] = i as u32;
            next[*c] += 1;
        }
        out
    }

    /// The cube of `p`, the nearest one when it lies outside.
    fn cube(&self, p: DVec3) -> [usize; 3] {
        let at = ((p - self.lo) / self.size).to_array();
        // A negative number becomes 0.
        [0, 1, 2].map(|k| (at[k] as usize).min(self.counts[k] - 1))
    }

    fn number(&self, [x, y, z]: [usize; 3]) -> usize {
        (z * self.counts[1] + y) * self.counts[0] + x
    }

    /// Calls `each` for the particles of all cubes within `reach` of `p`;
    /// some of them are farther away.
    pub fn near(&self, p: DVec3, reach: f64, mut each: impl FnMut(u32)) {
        if self.items.is_empty() {
            return;
        }
        let (a, b) = (self.cube(p - reach), self.cube(p + reach));
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                // The cubes along x stand one after the other.
                let (first, last) = (self.number([a[0], y, z]), self.number([b[0], y, z]));
                let own = self.starts[first] as usize..self.starts[last + 1] as usize;
                self.items[own].iter().for_each(|i| each(*i));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Chance;

    #[test]
    fn the_grid_finds_what_looking_at_all_finds() {
        let mut chance = Chance::new(3);
        let mut points: Vec<DVec3> = (0..600).map(|_| chance.shift()).collect();
        // One far away makes the cubes larger, not the answer wrong.
        for far in [false, true] {
            if far {
                points.push(DVec3::new(400.0, -900.0, 50.0));
            }
            let grid = Grid::new(&points, 0.1);
            for p in points.iter().step_by(17) {
                let mut found = Vec::new();
                grid.near(*p, 0.23, |i| {
                    if points[i as usize].distance(*p) < 0.23 {
                        found.push(i);
                    }
                });
                found.sort_unstable();
                let all =
                    (0..points.len() as u32).filter(|i| points[*i as usize].distance(*p) < 0.23);
                assert_eq!(found, all.collect::<Vec<_>>());
            }
        }
        Grid::new(&[], 1.0).near(DVec3::ZERO, 1.0, |_| panic!("nothing is there"));
    }

    /// Cubes without a size, or points without a place, end in some grid.
    #[test]
    fn a_grid_of_no_size_is_made_all_the_same() {
        let points = [DVec3::ZERO, DVec3::ONE];
        for size in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut found = 0;
            Grid::new(&points, size).near(DVec3::ZERO, 2.0, |_| found += 1);
            assert_eq!(found, 2, "{size}");
        }
        Grid::new(&[DVec3::ZERO, DVec3::splat(f64::INFINITY)], 1.0);
    }
}
