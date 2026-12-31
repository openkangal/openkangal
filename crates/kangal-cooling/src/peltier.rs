// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cooler driven by a current (docs/design/cooling-items.md, "Peltier
//! coolers").

use crate::Link;

/// The whole module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peltier {
    /// V/K.
    pub seebeck: f64,
    /// Ohm.
    pub ohms: f64,
    /// W/K.
    pub conducts: f64,
}

/// What it does between two temperatures, W.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pumped {
    pub takes: f64,
    pub needs: f64,
    pub gives: f64,
}

impl Peltier {
    /// From its data sheet: the largest difference (K) with the current (A)
    /// and the voltage (V) there, the hot side at `hot` K. `None`: the values
    /// do not go together.
    pub fn from_sheet(most_apart: f64, amps: f64, volts: f64, hot: f64) -> Option<Peltier> {
        let cold = hot - most_apart;
        let seebeck = volts / hot;
        let ohms = seebeck * cold / amps;
        let conducts = (seebeck * cold * amps - 0.5 * amps * amps * ohms) / most_apart;
        let good = [cold, seebeck, ohms, conducts]
            .iter()
            .all(|v| *v > 0.0 && v.is_finite());
        good.then_some(Peltier {
            seebeck,
            ohms,
            conducts,
        })
    }

    /// Between its cold and its hot side, K.
    pub fn at(&self, amps: f64, cold: f64, hot: f64) -> Pumped {
        let warms = amps * amps * self.ohms;
        let back = self.conducts * (hot - cold);
        let takes = self.seebeck * amps * cold - 0.5 * warms - back;
        let needs = self.seebeck * amps * (hot - cold) + warms;
        Pumped {
            takes,
            needs,
            gives: takes + needs,
        }
    }

    /// What its cold side is to a face, with `beyond` K/W from the hot side to
    /// `around` K. `None`: the hot side cannot give off what the current
    /// makes, and runs away.
    pub fn link(&self, amps: f64, beyond: f64, around: f64) -> Option<Link> {
        let (pumps, warms) = (self.seebeck * amps, 0.5 * amps * amps * self.ohms);
        // The hot side: rest T_hot = around / beyond + warms + conducts T_cold.
        let rest = self.conducts + 1.0 / beyond - pumps;
        let settles = rest > 0.0;
        if !settles {
            return None;
        }
        let conducts = pumps + self.conducts - self.conducts * self.conducts / rest;
        let set = warms + self.conducts * (around / beyond + warms) / rest;
        (conducts > 0.0).then_some(Link {
            conducts,
            around: set / conducts,
        })
    }

    /// The hot side then, K, with the cold one at `cold`.
    pub fn hot_side(&self, amps: f64, beyond: f64, around: f64, cold: f64) -> f64 {
        let (pumps, warms) = (self.seebeck * amps, 0.5 * amps * amps * self.ohms);
        (around / beyond + warms + self.conducts * cold) / (self.conducts + 1.0 / beyond - pumps)
    }

    /// The current up to `most` A that keeps the cold side coldest under
    /// `heat` W, and how cold that is, K.
    pub fn best(&self, heat: f64, beyond: f64, around: f64, most: f64) -> [f64; 2] {
        let cold = |amps: f64| {
            let link = self.link(amps, beyond, around);
            link.map_or(f64::INFINITY, |l| l.face(heat))
        };
        // It falls to one lowest place and rises from there on.
        const PARTS: usize = 200;
        let at = |i: usize| most * i as f64 / PARTS as f64;
        let least = (0..=PARTS).min_by(|a, b| cold(at(*a)).total_cmp(&cold(at(*b))));
        let least = least.unwrap_or(0);
        let (mut low, mut high) = (at(least.saturating_sub(1)), at((least + 1).min(PARTS)));
        for _ in 0..80 {
            let third = (high - low) / 3.0;
            match cold(low + third) < cold(high - third) {
                true => high -= third,
                false => low += third,
            }
        }
        let amps = 0.5 * (low + high);
        [amps, cold(amps)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near;

    fn cooler() -> Peltier {
        Peltier::from_sheet(68.0, 6.0, 15.4, 300.0).unwrap()
    }

    #[test]
    fn it_gives_its_data_sheet_back() {
        let p = cooler();
        near(p.seebeck, 0.051_333, 1e-5);
        near(p.ohms, 1.984_889, 1e-6);
        near(p.conducts, 0.525_412, 2e-6);
        assert!(p.at(6.0, 232.0, 300.0).takes.abs() < 1e-9);
        near(p.seebeck * 68.0 + 6.0 * p.ohms, 15.4, 1e-9);
        assert!(Peltier::from_sheet(310.0, 6.0, 15.4, 300.0).is_none());
    }

    #[test]
    fn at_three_amps() {
        let at = cooler().at(3.0, 280.0, 300.0);
        near(at.takes, 23.6798, 5e-6);
        near(at.needs, 20.9440, 5e-6);
        near(at.gives, 44.6238, 5e-6);
    }

    /// A chip of 20 W on it, a sink of 0.3 K/W in 298 K behind it.
    #[test]
    fn a_chip_on_it() {
        let p = cooler();
        near(p.link(0.0, 0.3, 298.0).unwrap().face(20.0), 342.0654, 1e-6);
        let cold = p.link(5.12, 0.3, 298.0).unwrap().face(20.0);
        near(cold, 274.0204, 1e-6);
        near(p.hot_side(5.12, 0.3, 298.0, cold), 323.5121, 1e-6);
        // The link is what the module takes between both.
        near(p.at(5.12, cold, 323.5121).takes, 20.0, 1e-4);
        let [amps, least] = p.best(20.0, 0.3, 298.0, 6.0);
        assert!((amps - 5.12).abs() < 0.01, "{amps}");
        assert!(least <= cold);
        // With a poor sink the hot side runs away.
        assert!(p.link(60.0, 1.0, 298.0).is_none());
    }
}
