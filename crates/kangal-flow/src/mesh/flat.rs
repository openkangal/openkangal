// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat cells along walls (`grid/layers/`). The third root of the volume says nothing of
//! a cell a thousand times as long as high: what is asked for is its length along a way.

use glam::DVec3;

/// Cells in columns on the walls, the last ones of the fluid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    /// The number of the first; all after it are flat too.
    pub first: usize,
    /// Of each the way across it: square to its wall, as long as the cell is high, m.
    pub across: Vec<DVec3>,
    /// The cells of each column, the first and one past the last, from the wall outwards. One
    /// column begins where the last has ended.
    pub columns: Vec<[u32; 2]>,
}

impl Flat {
    /// The way across a cell, if it is a flat one.
    pub fn of(&self, cell: usize) -> Option<DVec3> {
        self.across.get(cell.checked_sub(self.first)?).copied()
    }

    /// How long a cell with this volume is: along its wall if it is flat.
    pub fn long(&self, cell: usize, volume: f64) -> f64 {
        match self.of(cell) {
            Some(across) => (volume / across.length()).sqrt(),
            None => volume.cbrt(),
        }
    }

    /// How high a cell is, or how long if it is not flat.
    pub fn high(&self, cell: usize, volume: f64) -> f64 {
        self.of(cell).map_or(volume.cbrt(), |a| a.length())
    }

    /// How far it is through a cell along `way`, on average.
    pub fn along(&self, cell: usize, volume: f64, way: DVec3) -> f64 {
        let Some(across) = self.of(cell) else {
            return volume.cbrt();
        };
        let high = across.length();
        let long = (volume / high).sqrt();
        let Some(way) = way.try_normalize() else {
            return long;
        };
        let up = (way.dot(across).abs() / high).min(1.0);
        1.0 / (up / high + (1.0 - up * up).sqrt() / long)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_cell_is_as_long_as_the_way_through_it() {
        let flat = Flat {
            first: 1,
            across: vec![DVec3::Y * 1e-3],
            columns: vec![[1, 2]],
        };
        let volume = 1e-3 * 0.5 * 0.5;
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-12, "{a} {b}");
        near(flat.along(1, volume, DVec3::X * 7.0), 0.5);
        near(flat.along(1, volume, -DVec3::Y), 1e-3);
        near(flat.along(1, volume, DVec3::ZERO), 0.5);
        near(flat.long(1, volume), 0.5);
        near(flat.high(1, volume), 1e-3);
        // The others are as they were, to the last digit.
        assert_eq!(flat.along(0, volume, DVec3::Y), volume.cbrt());
        assert_eq!(Flat::default().long(3, volume), volume.cbrt());
    }
}
