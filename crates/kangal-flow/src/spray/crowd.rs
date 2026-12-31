// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who a drop may meet in a cell. All ways are of a steady spray, so a drop is not met by
//! others at the same moment: it meets a few that the last pass left behind in the cell, as
//! often as they are there (after M. Sommerfeld, International Journal of Multiphase Flow 27,
//! 2001).

use crate::read::Chance;
use glam::DVec3;

/// Kept of a cell.
const KEPT: usize = 6;

/// One of the drops of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Fellow {
    pub diameter: f64,
    pub velocity: DVec3,
    /// K.
    pub temperature: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Crowd {
    cells: Vec<Few>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Few {
    /// Drops in the cell at any moment.
    count: f64,
    some: [Fellow; KEPT],
}

impl Crowd {
    pub(super) fn of(cells: usize) -> Crowd {
        Crowd {
            cells: vec![Few::default(); cells],
        }
    }

    /// `count` more like `one` in a cell: each place goes to it as often as its part of all.
    pub(super) fn add(&mut self, cell: usize, count: f64, one: Fellow, chance: &mut Chance) {
        let few = &mut self.cells[cell];
        few.count += count;
        for place in &mut few.some {
            if chance.part() * few.count <= count {
                *place = one;
            }
        }
    }

    /// One of a cell, and how many are in it.
    pub(super) fn meets(&self, cell: usize, chance: &mut Chance) -> Option<(Fellow, f64)> {
        let few = self.cells.get(cell).filter(|f| f.count > 0.0)?;
        let which = (chance.part() * KEPT as f64) as usize;
        Some((few.some[which.min(KEPT - 1)], few.count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_kept_as_often_as_it_is_there() {
        let mut large = 0;
        for k in 0..2000 {
            let mut chance = Chance::of(3, k);
            let mut crowd = Crowd::of(1);
            let one = |diameter| Fellow {
                diameter,
                ..Fellow::default()
            };
            crowd.add(0, 3.0, one(1.0), &mut chance);
            crowd.add(0, 1.0, one(2.0), &mut chance);
            let (met, count) = crowd.meets(0, &mut chance).unwrap();
            assert_eq!(count, 4.0);
            large += usize::from(met.diameter == 2.0);
        }
        assert!((400..600).contains(&large), "{large}");
        assert!(Crowd::default().meets(0, &mut Chance::of(0, 0)).is_none());
    }
}
