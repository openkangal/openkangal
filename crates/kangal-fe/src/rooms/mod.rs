// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rooms that faces close all round, full of a gas, a liquid or both: how
//! their pressure answers to their volume. `skin.rs`: are the faces closed;
//! `hole.rs`: a gas that leaves through a hole. The nonlinear study
//! (`nonlinear/rooms.rs`) and `kangal-impact` push with it. Units: mm, N, MPa,
//! s, t. Design: `docs/design/closed-rooms.md`.

mod hole;
mod skin;

pub use hole::{Gas, Hole, MOST_LOST};
pub use skin::{Origin, RoomFault, Sides};

/// The pressure of the air where nothing else is said, MPa.
pub const AIR: f64 = 0.101325;

/// What a room is full of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filling {
    /// `p V^ratio` stays: 1 where the heat goes out, 1.4 for air that has no
    /// time for that.
    Gas { ratio: f64 },
    /// The pressure rises by `bulk` times the part of the volume that is
    /// taken from it.
    Liquid { bulk: f64 },
    /// A liquid with gas above it: `liquid` is its part of the volume when the
    /// room was closed.
    Both { ratio: f64, bulk: f64, liquid: f64 },
}

/// A room when it was closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closed {
    /// Absolute.
    pub pressure: f64,
    pub volume: f64,
}

/// The absolute pressure of a room, and what it rises by for a volume that is
/// smaller by 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Answer {
    pub pressure: f64,
    pub firm: f64,
}

/// Rounds of halving, which leave nothing but rounding.
const ROUNDS: usize = 120;

impl Filling {
    /// `Err`: what is wrong with it, in words.
    pub fn check(&self) -> Result<(), &'static str> {
        let positive = |v: f64| v > 0.0 && v.is_finite();
        let sound = |ratio: f64| (1.0..=3.0).contains(&ratio);
        match *self {
            Filling::Gas { ratio } if !sound(ratio) => {
                Err("the exponent of the gas in a room must be between 1 and 3")
            }
            Filling::Liquid { bulk } if !positive(bulk) => {
                Err("the liquid in a room needs a bulk modulus above zero")
            }
            Filling::Both {
                ratio,
                bulk,
                liquid,
            } => {
                Filling::Gas { ratio }.check()?;
                Filling::Liquid { bulk }.check()?;
                match liquid > 0.0 && liquid < 1.0 {
                    true => Ok(()),
                    false => Err(
                        "the liquid must fill more than nothing of the room and less \
                                  than all of it",
                    ),
                }
            }
            _ => Ok(()),
        }
    }

    /// Does it need an absolute pressure above zero? A liquid can be pulled as
    /// far as its own law goes; whether it tears is not asked here.
    pub fn is_gaseous(&self) -> bool {
        !matches!(self, Filling::Liquid { .. })
    }

    /// The room at the volume `now`; `None` when it has none left, or its
    /// contents do not go into it.
    pub fn at(&self, closed: Closed, now: f64) -> Option<Answer> {
        let Closed { pressure, volume } = closed;
        if !(now > 0.0 && volume > 0.0 && now.is_finite()) {
            return None;
        }
        if self.is_gaseous() && pressure < 0.0 {
            return None;
        }
        match *self {
            Filling::Gas { ratio } => {
                let pressure = pressure * (volume / now).powf(ratio);
                Some(Answer {
                    pressure,
                    firm: ratio * pressure / now,
                })
            }
            Filling::Liquid { bulk } => Some(Answer {
                pressure: pressure + bulk * (volume - now) / volume,
                firm: bulk / volume,
            }),
            Filling::Both {
                ratio,
                bulk,
                liquid,
            } => both(closed, now, [ratio, bulk, liquid]),
        }
    }
}

/// Liquid and gas share one pressure, which is found by halving: the volume of
/// each falls as it rises.
fn both(closed: Closed, now: f64, [ratio, bulk, liquid]: [f64; 3]) -> Option<Answer> {
    let Closed { pressure, volume } = closed;
    if pressure <= 0.0 {
        return None;
    }
    let wet = |p: f64| liquid * volume * (1.0 - (p - pressure) / bulk);
    let dry = |p: f64| (1.0 - liquid) * volume * (pressure / p).powf(1.0 / ratio);
    let over = |p: f64| wet(p) + dry(p) - now;
    // At the highest the liquid itself would be pressed to nothing.
    let (mut low, mut high) = (1e-12 * pressure, pressure + bulk);
    if over(low) < 0.0 || over(high) > 0.0 {
        return None;
    }
    for _ in 0..ROUNDS {
        // Between numbers far apart the middle of their logarithms.
        let middle = match high > 4.0 * low {
            true => (low * high).sqrt(),
            false => 0.5 * (low + high),
        };
        if over(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let p = 0.5 * (low + high);
    let gives = liquid * volume / bulk + dry(p) / (ratio * p);
    Some(Answer {
        pressure: p,
        firm: 1.0 / gives,
    })
}

#[cfg(test)]
mod tests;
