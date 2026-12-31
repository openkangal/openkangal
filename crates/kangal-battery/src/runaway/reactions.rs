// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens in a cell that gets hot, by the rates of T. D. Hatchard et
//! al., J. Electrochem. Soc. 148 (2001) A755, with the electrolyte of G.-H.
//! Kim et al., J. Power Sources 170 (2007) 476. The numbers were compared
//! with their reprints in J. Electrochem. Soc. 162 (2015) A2163, table II,
//! and doi 10.1149/1945-7111/acf4c1, tables I and II. They were measured on cells with
//! graphite and lithium cobalt oxide.

use crate::layers::GAS;

/// 1/s and J/mol of each reaction.
const FILM: [f64; 2] = [1.667e15, 1.3508e5];
const NEGATIVE: [f64; 2] = [2.5e13, 1.3508e5];
const POSITIVE: [f64; 2] = [6.667e13, 1.396e5];
const ELECTROLYTE: [f64; 2] = [5.14e25, 2.74e5];
/// J/kg of the material that reacts.
const HEATS: [f64; 4] = [2.57e5, 1.714e6, 3.14e5, 1.55e5];
/// The film on the graphite at the start, and the thickness that slows the
/// reaction behind it by e.
const THICKNESS: f64 = 0.033;
const START: Progress = Progress {
    film: 0.15,
    lithium: 0.75,
    thickness: THICKNESS,
    oxide: 0.04,
    electrolyte: 1.0,
};

/// What can react in a cell, kg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contents {
    pub carbon: f64,
    pub oxide: f64,
    pub electrolyte: f64,
    /// All heats times this.
    pub heats: f64,
}

/// How far the reactions are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// Of the film on the graphite, and of the lithium in it, what is left.
    pub film: f64,
    pub lithium: f64,
    pub thickness: f64,
    /// Of the oxide, what has turned; of the electrolyte, what is left.
    pub oxide: f64,
    pub electrolyte: f64,
}

impl Default for Progress {
    fn default() -> Progress {
        START
    }
}

impl Contents {
    /// Of the measured 18650 cell.
    pub const MEASURED: Contents = Contents {
        carbon: 8.08e-3,
        oxide: 16.16e-3,
        electrolyte: 5.38e-3,
        heats: 1.0,
    };
    /// Ah of that cell.
    pub const MEASURED_CAPACITY: f64 = 2.8;

    /// A cell of `capacity`, Ah, with the same per Ah.
    pub fn of(capacity: f64) -> Contents {
        let times = capacity / Contents::MEASURED_CAPACITY;
        let m = Contents::MEASURED;
        Contents {
            carbon: times * m.carbon,
            oxide: times * m.oxide,
            electrolyte: times * m.electrolyte,
            heats: 1.0,
        }
    }

    /// J that all reactions set free together.
    pub fn heat(&self) -> f64 {
        let [film, lithium, oxide, electrolyte] = HEATS;
        self.heats
            * (self.carbon * (film * START.film + lithium * START.lithium)
                + self.oxide * oxide * (1.0 - START.oxide)
                + self.electrolyte * electrolyte)
    }

    /// With heats that make `joule` together.
    pub fn with_heat(self, joule: f64) -> Contents {
        let plain = Contents { heats: 1.0, ..self };
        Contents {
            heats: joule / plain.heat(),
            ..self
        }
    }
}

fn rate([often, energy]: [f64; 2], kelvin: f64) -> f64 {
    often * (-energy / (GAS * kelvin)).exp()
}

impl Progress {
    /// W at `kelvin` as they stand now.
    pub fn power(&self, of: &Contents, kelvin: f64) -> f64 {
        let [film, lithium, oxide, electrolyte] = HEATS;
        let slowed = rate(NEGATIVE, kelvin) * (-self.thickness / THICKNESS).exp();
        of.heats
            * (of.carbon
                * (film * rate(FILM, kelvin) * self.film + lithium * slowed * self.lithium)
                + of.oxide * oxide * rate(POSITIVE, kelvin) * self.oxide * (1.0 - self.oxide)
                + of.electrolyte * electrolyte * rate(ELECTROLYTE, kelvin) * self.electrolyte)
    }

    /// Goes on for `step` at `kelvin`; J set free. Each reaction is solved
    /// as it is at one temperature, so nothing reacts more than is there.
    pub fn pass(&mut self, of: &Contents, kelvin: f64, step: f64) -> f64 {
        let [film, lithium, oxide, electrolyte] = HEATS;
        let before = *self;
        self.film *= (-rate(FILM, kelvin) * step).exp();
        self.electrolyte *= (-rate(ELECTROLYTE, kelvin) * step).exp();
        let slowed = rate(NEGATIVE, kelvin) * (-self.thickness / THICKNESS).exp();
        self.lithium *= (-slowed * step).exp();
        // What lithium goes makes the film thicker by as much.
        self.thickness += before.lithium - self.lithium;
        let grows = (rate(POSITIVE, kelvin) * step).min(700.0).exp();
        self.oxide = self.oxide * grows / (1.0 - self.oxide + self.oxide * grows);
        of.heats
            * (of.carbon
                * (film * (before.film - self.film) + lithium * (before.lithium - self.lithium))
                + of.oxide * oxide * (self.oxide - before.oxide)
                + of.electrolyte * electrolyte * (before.electrolyte - self.electrolyte))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_heat_comes_out_once() {
        let c = Contents::of(5.0);
        let mut p = Progress::default();
        let mut sum = 0.0;
        for k in 0..20_000 {
            let kelvin = 400.0 + 0.05 * f64::from(k);
            sum += p.pass(&c, kelvin, 0.5);
        }
        assert!((sum / c.heat() - 1.0).abs() < 1e-3, "{sum} {}", c.heat());
        assert!((c.with_heat(5e4).heat() - 5e4).abs() < 1e-6);
        // A short step gives the power.
        let p = Progress::default();
        let own = { p }.pass(&c, 420.0, 1e-3) / 1e-3;
        assert!((own / p.power(&c, 420.0) - 1.0).abs() < 1e-4);
    }
}
