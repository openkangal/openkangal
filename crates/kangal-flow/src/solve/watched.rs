// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values a user follows over the rounds.

use super::rounds::Solver;
use crate::Watched;
use glam::DVec3;

impl Solver<'_> {
    pub fn watched(&self) -> Vec<f64> {
        let wanted = &self.options.watched;
        let force = |w: &Watched| matches!(w, Watched::Force { .. });
        let walls = if wanted.iter().any(force) {
            self.walls()
        } else {
            Vec::new()
        };
        let openings = if wanted.iter().all(force) {
            Vec::new()
        } else {
            self.openings()
        };
        let at = |place| openings.iter().find(|o| o.place == place);
        (wanted.iter())
            .map(|w| match w {
                Watched::Force { walls: on, along } => (walls.iter())
                    .filter(|w| on.contains(&w.place))
                    .map(|w| (w.area * w.pressure + w.shear * w.area.length()).dot(*along))
                    .sum(),
                Watched::VolumeFlow(place) => at(*place).map_or(f64::NAN, |o| o.volume_flow),
                Watched::Pressure(p) => self.cell_at(*p).map_or(f64::NAN, |c| self.state.p[c]),
                Watched::Speed(p) => self
                    .cell_at(*p)
                    .map_or(f64::NAN, |c| self.state.u[c].length()),
                Watched::PressureLoss(from, to) => match (at(*from), at(*to)) {
                    (Some(a), Some(b)) => a.total_pressure - b.total_pressure,
                    _ => f64::NAN,
                },
            })
            .collect()
    }

    /// The cell whose middle is nearest to `p`.
    fn cell_at(&self, p: DVec3) -> Option<usize> {
        let far = |c: &usize| self.cells.centre[*c].distance_squared(p);
        (0..self.cells.count()).min_by(|a, b| far(a).total_cmp(&far(b)))
    }
}
