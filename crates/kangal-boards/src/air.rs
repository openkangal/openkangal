// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the air takes from the two sides of a board (docs/design/boards.md,
//! "Air"): formulas for flat plates, or films by place from a computed flow.

use crate::error::{bad, BoardError};
use kangal_heat::{Fluid, Surface};

/// mW in a W.
const MILLI: f64 = 1e-3;
/// W/(mm²·K⁴).
const STEFAN: f64 = 5.670_374_419e-14;

/// Of a film at one place: W/(mm²·K), and the temperature it is counted from.
pub type AtPlace = [f64; 2];

/// How the air moves along the board.
#[derive(Clone, Debug, PartialEq)]
pub enum Air {
    /// One film coefficient on both sides, W/(mm²·K).
    Film(f64),
    /// Still air; the board stands upright and is so high, mm.
    Upright { height: f64 },
    /// Still air; the board lies level with its top up. The size of a side is
    /// its area over its outline, mm.
    Level { size: f64 },
    /// Air blown along both sides, mm/s, over a way of so many mm.
    Blown { speed: f64, length: f64 },
    /// On each cell of the top and of the bottom.
    ByPlace {
        top: Vec<AtPlace>,
        bottom: Vec<AtPlace>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Surroundings {
    pub air: Air,
    /// Of the air and of what the board radiates to, K.
    pub around: f64,
    /// 0: nothing is radiated.
    pub emissivity: f64,
}

/// From here on air along a plate is turbulent behind its front.
const TURBULENT: f64 = 5e5;
/// The formulas for a plate go up to here.
const MOST: f64 = 1e8;

impl Surroundings {
    pub(crate) fn check(&self, cells: usize) -> Result<(), BoardError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let film = |f: &AtPlace| f[0] >= 0.0 && f[0].is_finite() && above(f[1]);
        let good = match &self.air {
            Air::Film(h) => *h >= 0.0 && h.is_finite(),
            Air::Upright { height } => above(*height),
            Air::Level { size } => above(*size),
            Air::Blown { speed, length } => {
                if self.reynolds(*speed, *length) > MOST {
                    return Err(bad("the air is too fast for the formula of a plate"));
                }
                above(*speed) && above(*length)
            }
            Air::ByPlace { top, bottom } => {
                let all = [top, bottom];
                all.iter().all(|s| s.len() == cells && s.iter().all(film))
            }
        };
        let sound = good && above(self.around) && (0.0..=1.0).contains(&self.emissivity);
        sound.then_some(()).ok_or_else(|| bad("the air around"))
    }

    fn reynolds(&self, speed: f64, length: f64) -> f64 {
        speed * length / Fluid::air().viscosity.at(self.around)
    }

    /// The film of cell `n` on a side whose mean temperature is `mean`, W/(mm²·K),
    /// and the temperature it is counted from; without radiation.
    pub(crate) fn film(&self, top: bool, n: usize, mean: f64) -> AtPlace {
        let still = |s: Surface| MILLI * s.film(&Fluid::air(), mean, self.around);
        let h = match &self.air {
            Air::Film(h) => *h,
            Air::Upright { height } => still(Surface::Upright { height: *height }),
            Air::Level { size } if top => still(Surface::LooksUp { size: *size }),
            Air::Level { size } => still(Surface::LooksDown { size: *size }),
            Air::Blown { speed, length } => self.blown(*speed, *length, mean),
            Air::ByPlace { top: a, bottom: b } => return if top { a[n] } else { b[n] },
        };
        [h, self.around]
    }

    /// The mean film along a plate that is warm from its front on.
    fn blown(&self, speed: f64, length: f64, mean: f64) -> f64 {
        let air = Fluid::air();
        let t = 0.5 * (mean + self.around);
        let nu = air.viscosity.at(t);
        let reynolds = speed * length / nu;
        let prandtl = nu / air.diffusivity.at(t);
        let laminar = 0.664 * reynolds.sqrt();
        // The front stays laminar up to TURBULENT.
        let mixed = 0.037 * reynolds.powf(0.8) - 871.0;
        let nusselt = if reynolds > TURBULENT {
            mixed.max(laminar)
        } else {
            laminar
        };
        MILLI * nusselt * prandtl.cbrt() * air.conductivity.at(t) / length
    }

    /// What a surface at `t` radiates, as a film, W/(mm²·K).
    pub(crate) fn radiated(&self, t: f64) -> f64 {
        let a = self.around;
        self.emissivity * STEFAN * (t * t + a * a) * (t + a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(air: Air) -> Surroundings {
        Surroundings {
            air,
            around: 300.0,
            emissivity: 0.0,
        }
    }

    /// Air of 300 K at 1 m/s along 100 mm: Re = 6300, Nu = 46.8, 12.3 W/(m²·K).
    #[test]
    fn blown_air_as_in_the_books() {
        let s = with(Air::Blown {
            speed: 1000.0,
            length: 100.0,
        });
        let h = 1e6 * s.film(true, 0, 300.0)[0];
        assert!((h - 12.3).abs() < 0.2, "{h}");
        // Fast: the turbulent part counts, and there is no step down.
        let at = |speed: f64| s.blown(speed, 1000.0, 300.0);
        assert!(at(20_000.0) > 1.5 * at(20_000.0 / 4.0));
        let steps: Vec<f64> = (1..200).map(|i| at(100.0 * i as f64)).collect();
        assert!(steps.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn a_level_board_loses_more_on_top() {
        let s = with(Air::Level { size: 25.0 });
        let [up, down] = [true, false].map(|top| s.film(top, 0, 340.0)[0]);
        assert!(up > 1.5 * down);
        let black = Surroundings {
            emissivity: 1.0,
            ..with(Air::Film(0.0))
        };
        // 4 σ T³ of a black wall near 300 K: 6.1 W/(m²·K).
        assert!((1e6 * black.radiated(300.0) - 6.12).abs() < 0.02);
    }
}
