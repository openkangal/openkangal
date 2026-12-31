// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values a user follows over the rounds, and where the gas is choked.

use super::rounds::Solver;
use super::GasCondition;
use crate::Watched;
use glam::DVec3;

/// This part of what passes has to go through the speed of sound for a place that holds all
/// of it back.
const NEARLY_ALL: f64 = 0.9;

impl Solver<'_> {
    /// Forces count from the first pressure that is given, flows in kg/s.
    pub fn watched(&self) -> Vec<f64> {
        let wanted = &self.options.watched;
        if wanted.is_empty() {
            return Vec::new();
        }
        let around = (self.case.conditions.iter()).find_map(|(_, c)| match c {
            GasCondition::Pressure(p, _)
            | GasCondition::Quiet(p, ..)
            | GasCondition::Stream(_, p, _) => Some(*p),
            _ => None,
        });
        let around = around.unwrap_or(0.0);
        let (walls, openings) = (self.walls(), self.openings());
        let at = |place| openings.iter().find(|o| o.place == place);
        (wanted.iter())
            .map(|w| match w {
                Watched::Force { walls: on, along } => (walls.iter())
                    .filter(|w| on.contains(&w.place))
                    .map(|w| {
                        let push = w.area * (w.pressure - around) + w.shear * w.area.length();
                        push.dot(*along)
                    })
                    .sum(),
                Watched::VolumeFlow(place) => at(*place).map_or(f64::NAN, |o| o.mass_flow),
                Watched::Pressure(p) => self.cell_at(*p).map_or(f64::NAN, |c| self.now[c].pressure),
                Watched::Speed(p) => self
                    .cell_at(*p)
                    .map_or(f64::NAN, |c| self.now[c].velocity.length()),
                Watched::PressureLoss(from, to) => match (at(*from), at(*to)) {
                    (Some(a), Some(b)) => a.total_pressure - b.total_pressure,
                    _ => f64::NAN,
                },
            })
            .collect()
    }

    /// The middle of the place where all that passes reaches the speed of sound, seen from
    /// the walls: there a lower pressure behind it draws no more through.
    pub fn choked(&self) -> Option<DVec3> {
        let gas = &self.case.gas;
        let openings = self.openings();
        let passes: f64 = openings.iter().map(|o| o.mass_flow.max(0.0)).sum();
        // From outside a stream has no place it has to go through.
        let is_stream = |c: &GasCondition| matches!(c, GasCondition::Stream(..));
        if passes <= 0.0 || self.case.conditions.iter().any(|(_, c)| is_stream(c)) {
            return None;
        }
        // Seen from what turns with the gas, as the passage is.
        let mach =
            |q: &super::point::Point, moves: DVec3| (q.velocity - moves).length() / q.sound(gas);
        // What goes from below the speed of sound to above it.
        let (mut through, mut middle, mut size) = (0.0, DVec3::ZERO, 0.0);
        let mut add = |up: f64, down: f64, rate: f64, at: DVec3| {
            let (up, down, rate) = if rate < 0.0 {
                (down, up, -rate)
            } else {
                (up, down, rate)
            };
            if up < 1.0 && down >= 1.0 {
                through += rate;
                middle += at * rate;
                size += rate;
            }
        };
        for (i, (f, rate)) in self.cells.faces.iter().zip(&self.flux).enumerate() {
            let (a, b) = (f.from as usize, f.to as usize);
            let at = self.cells.centre[a] + f.start;
            let by = self.moves[i];
            add(mach(&self.now[a], by), mach(&self.now[b], by), *rate, at);
        }
        for (i, c, _) in self.cells.outer() {
            let at = self.cells.centre[c] + self.cells.bounds[i].offset;
            let rate = self.flux_out[i].mass;
            // At the end itself the speed of sound is reached at most.
            let by = self.moves_at[i];
            if rate > 0.0 && mach(&self.now[c], by) < 1.0 && mach(&self.at[i], by) > 0.99 {
                add(0.0, 1.0, rate, at);
            }
        }
        (through > NEARLY_ALL * passes).then(|| middle / size)
    }

    /// The cell whose middle is nearest to `p`.
    fn cell_at(&self, p: DVec3) -> Option<usize> {
        let far = |c: &usize| self.cells.centre[*c].distance_squared(p);
        (0..self.cells.count()).min_by(|a, b| far(a).total_cmp(&far(b)))
    }
}
