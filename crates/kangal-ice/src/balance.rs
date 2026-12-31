// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat and water at one place of a wall (B. L. Messinger 1953, in heat contents): what strikes
//! it and what runs to it freezes, dries or runs on.
//!
//! Heat is counted from water at 0 °C: water holds `cw t`, ice `ci t - melts`, vapour
//! `cw t + steams`.

use crate::air::{over_ice, over_water};

/// J/kg: to melt ice, and to dry water at 0 °C.
pub const MELTS: f64 = 333.4e3;
pub const STEAMS: f64 = 2.5e6;
/// J/(kg K), of water, ice and air.
pub const WATER: f64 = 4218.0;
const ICE: f64 = 2050.0;
pub const HEAT_OF_AIR: f64 = 1004.8;
/// Vapour to air by weight, at the same pressure.
const LIGHTER: f64 = 0.622;
/// The wall is looked for between these, °C.
const RANGE: [f64; 2] = [-120.0, 1000.0];

/// What is known at one place, for each m² of wall and second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    /// Water that strikes it, kg/(m² s), out of a cloud of this temperature and speed, m/s.
    pub lands: f64,
    pub cloud: f64,
    pub speed: f64,
    /// Water that runs to it, kg/(m² s), and how warm it is.
    pub comes: f64,
    pub comes_at: f64,
    /// Heat from inside, W/m².
    pub heat: f64,
    /// Exchange of heat, W/(m² K), and of vapour, kg/(m² s).
    pub film: f64,
    pub soaks: f64,
    /// How warm the wall would be by the air alone.
    pub by_air: f64,
    /// Of the air on the wall, Pa, and of the vapour in it.
    pub pressure: f64,
    pub moist: f64,
}

/// What came of it, for each m² of wall and second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    /// Of the wall, °C.
    pub at: f64,
    /// kg/(m² s).
    pub ice: f64,
    pub runs_on: f64,
    pub dries: f64,
}

impl Spot {
    /// Water there, kg/(m² s).
    pub fn has(&self) -> f64 {
        self.lands + self.comes
    }

    /// The vapour of a cloud whose moisture is this part of what the air takes, over water, seen at
    /// the wall: `far` is the pressure of the air far away, Pa.
    pub fn moisture(part: f64, cloud: f64, pressure: f64, far: f64) -> f64 {
        part * over_water(cloud) * pressure / far
    }

    fn dries(&self, t: f64) -> f64 {
        let over = match t < 0.0 {
            true => over_ice(t),
            false => over_water(t),
        };
        let all = LIGHTER * self.soaks * (over - self.moist) / self.pressure;
        all.max(0.0).min(self.has())
    }

    /// Heat that comes less heat that goes while the wall is at `t` and `ice` of the water
    /// freezes, W/m². `ice` is what stays: what freezes and dries off the ice gives the heat of
    /// melting and takes it again, so it leaves as vapour out of water does.
    fn left(&self, t: f64, ice: f64) -> f64 {
        let dries = self.dries(t);
        let ice = ice.min(self.has() - dries);
        let runs = self.has() - dries - ice;
        self.lands * (WATER * self.cloud + 0.5 * self.speed * self.speed)
            + self.comes * WATER * self.comes_at
            + self.heat
            - self.film * (t - self.by_air)
            - dries * (WATER * t + STEAMS)
            - ice * (ICE * t - MELTS)
            - runs * WATER * t
    }

    /// The heat a wet place at 0 °C loses beside that of freezing, W/m².
    pub fn loses(&self) -> f64 {
        -self.left(0.0, 0.0)
    }

    pub fn settle(&self) -> Found {
        let dries = self.dries(0.0);
        let there = self.has() - dries;
        let ice = self.loses() / MELTS;
        if there > 0.0 && (0.0..=there).contains(&ice) {
            return Found {
                at: 0.0,
                ice,
                runs_on: there - ice,
                dries,
            };
        }
        // More than there is: all of it freezes and the wall is colder. Else none does.
        let cold = ice > there;
        let frozen = if cold { f64::INFINITY } else { 0.0 };
        let [mut low, mut high] = match cold {
            true => [RANGE[0], 0.0],
            false => [0.0, RANGE[1]],
        };
        for _ in 0..100 {
            let middle = 0.5 * (low + high);
            match self.left(middle, frozen) > 0.0 {
                true => low = middle,
                false => high = middle,
            }
        }
        let at = 0.5 * (low + high);
        let dries = self.dries(at);
        let rest = self.has() - dries;
        Found {
            at,
            ice: if cold { rest } else { 0.0 },
            runs_on: if cold { 0.0 } else { rest },
            dries,
        }
    }

    /// A wall kept at `t` °C, above 0, and the heat that takes from inside, W/m²; that of
    /// [`Spot::heat`] is not counted.
    pub fn kept(&self, t: f64) -> (Found, f64) {
        let dries = self.dries(t);
        let found = Found {
            at: t,
            ice: 0.0,
            runs_on: self.has() - dries,
            dries,
        };
        (found, self.heat - self.left(t, 0.0))
    }
}
