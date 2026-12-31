// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plain bearing of any width by its whole film (docs/design/bearings.md,
//! "The whole film"): round or with lobes, with the places its oil comes in.

mod grid;
mod place;
mod ring;
mod squeezed;
#[cfg(test)]
mod tests;

pub(crate) use squeezed::share_of_short;

use crate::error::{check, not_negative};
use crate::oil::Warming;
use crate::plain::HEAT_OF_OIL;
use crate::support::VISCOUS;
use crate::{BearingError, Plain, PlainState};
use grid::Grid;
use place::Loaded;
use std::f64::consts::{PI, TAU};

/// The outline of the bush.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Outline {
    #[default]
    Round,
    /// Shells whose circle is larger than that of the bearing. The gap of
    /// [`Plain`] is that in the middle of each when the shaft is centred.
    Lobes {
        count: usize,
        /// The part of the gap of the shell that is gone in its middle: 0 is
        /// round, 0.5 usual.
        preload: f64,
        /// The middle of the first, from the load on in the way the shaft
        /// turns, radians.
        at: f64,
    },
}

/// Where the oil comes in. With lobes it is where they meet, whatever is said
/// here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Inlet {
    /// A line along the shaft where the gap is widest, wherever that is.
    #[default]
    Widest,
    /// A line at this angle from the load on in the way the shaft turns,
    /// radians.
    At(f64),
    /// One there and one opposite.
    Both(f64),
    /// A groove all round in the middle of the width; it feeds only under
    /// pressure.
    Round,
}

/// A bush with its oil supply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bush {
    pub size: Plain,
    pub outline: Outline,
    pub inlet: Inlet,
    /// Of the oil that comes in, over that of the room, MPa.
    pub pressure: f64,
    /// How much of the width the line takes, in its middle; above 0, up to 1.
    pub long: f64,
    /// Three times as many places in the film.
    pub fine: bool,
}

/// What the oil that comes in is like, and the film with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Warm {
    pub state: PlainState,
    /// Of the film, °C, and the viscosity it has there, mPa·s.
    pub film: f64,
    pub viscosity: f64,
}

/// Nodes round the bush, and from an end to the middle of its width.
const USUAL: [usize; 2] = [96, 7];
const FINE: [usize; 2] = [192, 11];
/// The most lobes.
const MOST: usize = 8;
/// The film settles on a temperature to this, K, in so many rounds.
const WARMTH: f64 = 0.05;
const ROUNDS: usize = 80;

impl Bush {
    /// Round, with a line of oil at the widest gap that is not pressed in.
    pub fn round(size: Plain) -> Bush {
        Bush {
            size,
            outline: Outline::Round,
            inlet: Inlet::Widest,
            pressure: 0.0,
            long: 1.0,
            fine: false,
        }
    }

    pub fn check(&self) -> Result<(), BearingError> {
        self.size.check()?;
        not_negative(self.pressure, "the pressure of the oil that comes in")?;
        check(
            self.long > 0.0 && self.long <= 1.0,
            "how much of the width the oil comes in over",
        )?;
        let angles = match self.inlet {
            Inlet::At(a) | Inlet::Both(a) => a.is_finite(),
            _ => true,
        };
        check(angles, "the angle at which the oil comes in")?;
        let ring = self.outline == Outline::Round && self.inlet == Inlet::Round;
        check(
            !ring || self.pressure > 0.0,
            "a groove all round without pressure: nothing presses its oil into the film",
        )?;
        if let Outline::Lobes { count, preload, at } = self.outline {
            check((2..=MOST).contains(&count), "the number of lobes")?;
            check((0.0..0.95).contains(&preload), "the preload of the lobes")?;
            check(at.is_finite(), "the angle of the first lobe")?;
        }
        Ok(())
    }

    /// The gap at angle `a` from the load when the shaft is centred, mm.
    fn gap(&self, a: f64) -> f64 {
        match self.outline {
            Outline::Round => self.size.gap,
            Outline::Lobes { count, preload, at } => {
                let one = TAU / count as f64;
                let off = (a - at + 0.5 * one).rem_euclid(one) - 0.5 * one;
                let shell = self.size.gap / (1.0 - preload);
                shell - (shell - self.size.gap) * off.cos()
            }
        }
    }

    fn grid(&self, [round, half]: [usize; 2]) -> Grid {
        Grid {
            round,
            half,
            ds: PI * self.size.diameter / round as f64,
            dz: 0.5 * self.size.width / (half - 1) as f64,
        }
    }

    /// The nodes with a given pressure: the ends, and where oil comes in.
    /// `widest`: the node round at which the gap is widest.
    fn held(&self, grid: &Grid, widest: usize) -> Vec<Option<f64>> {
        let (n, m) = (grid.round, grid.half);
        let mut out = vec![None; n * m];
        let node = |a: f64| (a.rem_euclid(TAU) / TAU * n as f64).round() as usize % n;
        let lines: Vec<usize> = match (self.outline, self.inlet) {
            (Outline::Lobes { count, at, .. }, _) => {
                let one = TAU / count as f64;
                (0..count)
                    .map(|j| node(at + (j as f64 + 0.5) * one))
                    .collect()
            }
            (_, Inlet::Widest) => vec![widest],
            (_, Inlet::At(a)) => vec![node(a)],
            (_, Inlet::Both(a)) => vec![node(a), node(a + PI)],
            (_, Inlet::Round) => {
                (0..n).for_each(|i| out[i * m + m - 1] = Some(self.pressure));
                Vec::new()
            }
        };
        // The middle always is a part of the line.
        let end = 0.5 * (1.0 - self.long) * (2 * (m - 1)) as f64;
        let first = (end.round() as usize).clamp(1, m - 1);
        for i in lines {
            (first..m).for_each(|k| out[i * m + k] = Some(self.pressure));
        }
        (0..n).for_each(|i| out[i * m] = Some(0.0));
        out
    }

    /// Carrying `load` N at `speed` rad/s, both above 0, with the viscosity of
    /// [`Plain`].
    pub fn at(&self, load: f64, speed: f64) -> Result<PlainState, BearingError> {
        self.on(self.usual(), load, speed)
    }

    fn usual(&self) -> [usize; 2] {
        match self.fine {
            true => FINE,
            false => USUAL,
        }
    }

    fn on(&self, nodes: [usize; 2], load: f64, speed: f64) -> Result<PlainState, BearingError> {
        self.check()?;
        let mut found = Loaded::find(self, nodes, load, speed, None)?;
        found.state(true)
    }

    /// With oil that warms in the film and thins; the viscosity of [`Plain`]
    /// does not count.
    pub fn warm(&self, load: f64, speed: f64, oil: &Warming) -> Result<Warm, BearingError> {
        self.warm_on(self.usual(), load, speed, oil)
    }

    fn warm_on(
        &self,
        nodes: [usize; 2],
        load: f64,
        speed: f64,
        oil: &Warming,
    ) -> Result<Warm, BearingError> {
        self.check()?;
        oil.check()?;
        let mut film = oil.enters + 5.0;
        let mut place = None;
        for _ in 0..ROUNDS {
            let viscosity = oil.viscosity(film)?;
            let own = Bush {
                size: Plain {
                    viscosity,
                    ..self.size
                },
                ..*self
            };
            let mut found = Loaded::find(&own, nodes, load, speed, place)?;
            let state = found.state(false)?;
            // One temperature for all of the film: half of the way.
            let next = oil.enters + 0.5 * oil.share * state.warmer;
            if (next - film).abs() < WARMTH {
                return Ok(Warm {
                    state: found.state(true)?,
                    film,
                    viscosity,
                });
            }
            place = Some(found.place());
            film = 0.5 * (film + next);
        }
        Err(BearingError::NoBalance)
    }
}

/// `viscosity` in MPa·s.
fn thick(viscosity: f64) -> f64 {
    VISCOUS * viscosity
}

/// How much warmer oil gets that takes `heat` mW, K.
fn warmer(heat: f64, flow: f64) -> f64 {
    heat / (flow * HEAT_OF_OIL)
}
