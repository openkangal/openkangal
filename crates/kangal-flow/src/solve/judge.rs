// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a round is off, over what is at work.

use super::edges::Meets;
use super::rounds::Solver;
use crate::{FlowError, Round};
use glam::DVec3;
use kangal_field::larger;

impl Solver<'_> {
    /// The residuals: what was off, over what is at work. Of several fluids each is
    /// measured by its own, for a stream of air is nothing beside one of water, and the
    /// worst counts.
    pub(super) fn judge(
        &mut self,
        off: &[f64],
        lost: &[f64],
        body: &[DVec3],
    ) -> Result<Round, FlowError> {
        let (cells, s, fluids) = (&self.cells, &self.state, &self.fluids);
        let fastest = kangal_field::largest(s.u.iter().map(|u| u.length()));
        let sound = off.iter().chain(lost).all(|v| v.is_finite());
        if !(fastest.is_finite() && sound && fastest < 1e8) {
            return Err(FlowError::Diverged(self.rounds.len() + 1));
        }
        let kinds = fluids.kinds.len();
        let (mut acting, mut passing, mut missing) =
            (vec![0.0; kinds], vec![0.0; kinds], vec![0.0; kinds]);
        for (i, ((b, v), lost)) in body.iter().zip(cells.volume).zip(lost).enumerate() {
            let k = fluids.number(i);
            acting[k] += b.length() * v;
            missing[k] += lost.abs();
        }
        for (i, c, shape) in cells.outer() {
            let (m, k) = (self.edges.meets[i], fluids.number(c));
            if let Meets::Wall(v) = m {
                acting[k] +=
                    self.viscosity_at[i] * shape.size / shape.apart * (v - s.u[c]).length();
            } else if m.is_opening() {
                acting[k] += (s.u_at[i] * s.flux_out[i]).length();
                passing[k] += 0.5 * s.flux_out[i].abs();
            }
        }
        let mut now = Round {
            fastest,
            ..Round::default()
        };
        for k in 0..kinds {
            if passing[k] == 0.0 {
                // A closed room: what passes through a cut across it.
                let own = |f: &(&f64, &crate::Face)| fluids.number(f.1.from as usize) == k;
                let all: f64 = (s.flux.iter().zip(&cells.faces))
                    .filter(own)
                    .map(|(f, _)| f.abs())
                    .sum();
                passing[k] = all / (3.0 * (cells.count() as f64).cbrt());
            }
            if acting[k] == 0.0 {
                // Nothing pushes or rubs from outside: what the flow carries.
                acting[k] = passing[k] * fastest;
            }
            self.acting[k] = self.acting[k].max(acting[k]);
            self.passing[k] = self.passing[k].max(passing[k]);
            now.mass = larger(now.mass, part(missing[k], self.passing[k]));
            now.momentum = larger(now.momentum, part(off[k], self.acting[k]));
        }
        Ok(now)
    }
}

/// What is `off` as a part of what is at work. In a fluid at rest nothing is
/// at work, and nothing is off either.
fn part(off: f64, of: f64) -> f64 {
    if off == 0.0 {
        0.0
    } else {
        off / of
    }
}

#[cfg(test)]
mod tests {
    use super::part;

    #[test]
    fn a_fluid_at_rest_has_nothing_left() {
        assert_eq!(part(0.0, 0.0), 0.0);
        assert_eq!(part(1.0, 4.0), 0.25);
        // Something off with nothing at work has not settled.
        assert_eq!(part(1.0, 0.0), f64::INFINITY);
        assert!(part(f64::NAN, 0.0).is_nan());
    }
}
