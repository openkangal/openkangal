// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points in a grid of cubes, to ask for those near a place.

use crate::HashMap;
use glam::DVec3;

pub(super) struct Places {
    cell: f64,
    own: HashMap<[u32; 3], Vec<(u32, DVec3)>>,
}

impl Places {
    /// `points` with their numbers; a search reaches as far as `cell`.
    pub fn new(cell: f64, points: impl Iterator<Item = (u32, DVec3)>) -> Places {
        let mut own: HashMap<[u32; 3], Vec<(u32, DVec3)>> = HashMap::default();
        for (n, p) in points {
            let key = cube(cell, p).map(|x| x as i32 as u32);
            own.entry(key).or_default().push((n, p));
        }
        Places { cell, own }
    }

    /// Those no farther than a cell from `p`, and some more.
    pub fn around(&self, p: DVec3) -> impl Iterator<Item = &(u32, DVec3)> {
        let [i, j, k] = cube(self.cell, p);
        (0..27).flat_map(move |n| {
            let key = [i + n % 3 - 1, j + n / 3 % 3 - 1, k + n / 9 - 1];
            self.own
                .get(&key.map(|x| x as i32 as u32))
                .into_iter()
                .flatten()
        })
    }
}

fn cube(cell: f64, p: DVec3) -> [i64; 3] {
    p.to_array().map(|x| (x / cell).floor() as i64)
}
