// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast vapour grows and falls together: many bubbles of one size, each of which grows as
//! Rayleigh found, `dR/dt = √(2/3 · (p_vapour - p) / density)` (Schnerr and Sauer 2001).

use super::case::Bubbles;
use std::f64::consts::PI;

/// Pressures nearer to that of the vapour than this part of the range at work are met in a
/// straight line, or the rate would jump at none.
const NEAR: f64 = 1e-5;
/// Of the vapour in a cell no more than this part falls together in a step.
const FALLS: f64 = 0.7;

pub(super) struct Rate {
    pub bubbles: Bubbles,
    pub boils: f64,
    /// kg/m³
    pub liquid: f64,
    pub vapour: f64,
    /// Pa: the range of the pressures at work.
    pub range: f64,
}

impl Rate {
    /// The radius of the bubbles that make this share of vapour, m.
    fn radius(&self, share: f64) -> f64 {
        let free = (1.0 - share).max(1e-6);
        (share / free * 3.0 / (4.0 * PI * self.bubbles.count)).cbrt()
    }

    /// The share the bubbles have before they grow.
    pub fn seeds(&self) -> f64 {
        let volume = self.bubbles.count * PI / 6.0 * self.bubbles.size.powi(3);
        volume / (1.0 + volume)
    }

    /// How fast the volume of a cubic metre grows, 1/s, as `known - eased * pressure`, with
    /// this share of vapour at the start of a step.
    pub fn grows(&self, share: f64, pressure: f64, step: f64) -> [f64; 2] {
        let below = self.boils - pressure;
        // What falls together leaves the seeds.
        let share = match below > 0.0 {
            true => share.max(self.seeds()),
            false => share,
        };
        if share <= 0.0 {
            return [0.0; 2];
        }
        let share = share.min(1.0);
        let mean = self.liquid + (self.vapour - self.liquid) * share;
        let surface = share * (1.0 - share) * 3.0 / self.radius(share.max(1e-12));
        let near = NEAR * self.range;
        let over = (2.0 / 3.0 / (self.liquid * below.abs().max(near))).sqrt();
        let eased = (self.liquid - self.vapour) / mean * surface * over;
        let most = FALLS * share / step;
        if below < 0.0 && -eased * below > most {
            return [-most, 0.0];
        }
        [eased * self.boils, eased]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water() -> Rate {
        Rate {
            bubbles: Bubbles::default(),
            boils: 2340.0,
            liquid: 998.0,
            vapour: 1.0,
            range: 1e5,
        }
    }

    /// At an even pressure below that of the vapour the radius grows evenly, as Rayleigh says.
    #[test]
    fn bubbles_grow_as_rayleigh_found() {
        let r = water();
        let (pressure, step) = (-20_000.0, 1e-9);
        let speed = (2.0f64 / 3.0 * (r.boils - pressure) / r.liquid).sqrt();
        let mut share = r.seeds();
        let start = r.radius(share);
        let steps = 4000;
        for _ in 0..steps {
            let [known, eased] = r.grows(share, pressure, step);
            let grows = known - eased * pressure;
            // A cubic metre that grows by itself takes its liquid with it: the vapour made is
            // the growth and what the lost liquid leaves.
            let made = grows / (1.0 / r.vapour - 1.0 / r.liquid);
            share += step * (made / r.vapour - share * grows);
        }
        let told = r.radius(share) - start;
        let own = speed * step * f64::from(steps);
        assert!((told / own - 1.0).abs() < 0.01, "{told} {own}");
    }

    #[test]
    fn it_falls_together_no_further_than_there_is() {
        let r = water();
        let [known, eased] = r.grows(0.2, 5e5, 1e-3);
        assert!((known + FALLS * 0.2 / 1e-3).abs() < 1e-9 && eased == 0.0);
        assert_eq!(r.grows(0.0, 5e5, 1e-3), [0.0; 2]);
        // Just at the pressure of the vapour nothing happens.
        let [known, eased] = r.grows(0.2, r.boils, 1e-3);
        assert!((known - eased * r.boils).abs() < 1e-9 * known);
    }
}
