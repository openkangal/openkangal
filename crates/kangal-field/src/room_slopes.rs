// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the velocity of a flow changes from place to place, on the even grid
//! its inside is kept on.

use crate::room_grid::{RoomGrid, RoomPoint};

/// mm in a metre: velocities are in m/s, places in mm.
const MM: f64 = 1000.0;

impl RoomGrid {
    /// The changes of the velocity at `p`, 1/s: row i holds those of its
    /// component i along x, y and z. Over one step of the grid to either side;
    /// beside a wall to the side of the fluid alone. `None` outside the fluid
    /// and in a passage of one point.
    pub fn slopes(&self, p: [f64; 3]) -> Option<[[f64; 3]; 3]> {
        let wet = |p| self.at(p).filter(|v| v.depth > 0.0);
        let here = wet(p)?;
        let mut out = [[0.0; 3]; 3];
        for k in 0..3 {
            let beside = |way: f64| {
                let mut q = p;
                q[k] += way * self.step;
                wet(q)
            };
            let (from, to, far): (RoomPoint, RoomPoint, f64) = match (beside(-1.0), beside(1.0)) {
                (Some(a), Some(b)) => (a, b, 2.0),
                (Some(a), None) => (a, here, 1.0),
                (None, Some(b)) => (here, b, 1.0),
                (None, None) => return None,
            };
            for (row, (a, b)) in out.iter_mut().zip(from.velocity.iter().zip(to.velocity)) {
                row[k] = MM * (b - a) / (far * self.step);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_velocity_that_changes_evenly_has_its_slopes_everywhere() {
        let rows = [[1.0, 2.0, 0.0], [-3.0, 0.5, 4.0], [0.0, 0.0, -1.5]];
        let mut g = RoomGrid {
            origin: [0.0; 3],
            step: 2.0,
            count: [6; 3],
            ..RoomGrid::default()
        };
        for i in 0..g.len() as u32 {
            let p = g.place([i % 6, i / 6 % 6, i / 36]);
            let of = |row: [f64; 3]| (0..3).map(|k| row[k] * p[k]).sum::<f64>() as f32;
            g.velocity.push(rows.map(of));
            g.pressure.push(0.0);
            g.depth.push(if p[0] > 1.0 { 1.0 } else { -1.0 });
        }
        // In the middle, on the border of the grid, and beside the wall.
        for p in [[5.0, 5.0, 5.0], [9.0, 10.0, 10.0], [3.0, 5.0, 5.0]] {
            let own = g.slopes(p).unwrap();
            for (own, wanted) in own.iter().flatten().zip(rows.iter().flatten()) {
                assert!((own - MM * wanted).abs() < 0.5, "{own} at {p:?}");
            }
        }
        assert_eq!(g.slopes([0.0, 5.0, 5.0]), None);
        assert_eq!(g.slopes([50.0; 3]), None);
    }
}
