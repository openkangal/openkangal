// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plane in the open on which light is measured without being stopped, such
//! as the height of the tables in a room.

use crate::surface::Ray;
use glam::DVec3;

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub corner: DVec3,
    /// Unit vectors square to each other; the light that counts comes against
    /// `side x up`.
    pub side: DVec3,
    pub up: DVec3,
    /// mm.
    pub cell: [f64; 2],
    pub count: [usize; 2],
    /// Of the cells, row by row along `side`: the others are not measured.
    pub counts: Vec<bool>,
}

impl Sheet {
    pub fn cells(&self) -> usize {
        self.count[0] * self.count[1]
    }

    pub fn is_sound(&self) -> bool {
        self.cells() > 0
            && self.counts.len() == self.cells()
            && self.counts.contains(&true)
            && self.cell.iter().all(|c| *c > 0.0 && c.is_finite())
    }

    /// m² of a cell.
    pub fn area(&self) -> f64 {
        1e-6 * self.cell[0] * self.cell[1]
    }

    /// The cell `ray` goes through from its front within `far`.
    pub(super) fn crossed(&self, ray: &Ray, far: f64) -> Option<usize> {
        let normal = self.side.cross(self.up);
        let lean = ray.along.dot(normal);
        if lean >= 0.0 {
            return None;
        }
        let way = (self.corner - ray.at).dot(normal) / lean;
        if !(way > 0.0 && way <= far) {
            return None;
        }
        let from = ray.to(way) - self.corner;
        let place = [
            from.dot(self.side) / self.cell[0],
            from.dot(self.up) / self.cell[1],
        ];
        let inside = |k: usize| place[k] >= 0.0 && place[k] < self.count[k] as f64;
        if !(inside(0) && inside(1)) {
            return None;
        }
        let cell = place[1] as usize * self.count[0] + place[0] as usize;
        self.counts[cell].then_some(cell)
    }

    pub fn middle_of(&self, cell: usize) -> DVec3 {
        let (i, k) = (cell % self.count[0], cell / self.count[0]);
        self.corner
            + self.side * (self.cell[0] * (i as f64 + 0.5))
            + self.up * (self.cell[1] * (k as f64 + 0.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_from_the_front_are_counted_in_their_cell() {
        let sheet = Sheet {
            name: "Table".into(),
            corner: DVec3::new(0.0, 0.0, 10.0),
            side: DVec3::X,
            up: DVec3::Y,
            cell: [2.0, 5.0],
            count: [3, 2],
            counts: vec![true, true, true, true, true, false],
        };
        assert!(sheet.is_sound());
        let down = |x: f64, y: f64| Ray::new(DVec3::new(x, y, 20.0), DVec3::NEG_Z);
        assert_eq!(sheet.crossed(&down(3.0, 6.0), 50.0), Some(4));
        assert_eq!(sheet.crossed(&down(5.0, 6.0), 50.0), None);
        assert_eq!(sheet.crossed(&down(3.0, 6.0), 9.0), None);
        assert_eq!(sheet.crossed(&down(7.0, 6.0), 50.0), None);
        let up = Ray::new(DVec3::new(3.0, 6.0, 0.0), DVec3::Z);
        assert_eq!(sheet.crossed(&up, 50.0), None);
        assert_eq!(sheet.middle_of(4), DVec3::new(3.0, 7.5, 10.0));
    }
}
