// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chokes and transformers: the smallest core that does what is asked and
//! stays cool enough, with its turns, gap, wire and heat
//! (docs/design/chokes.md).
//!
//! The way of the core number `Ae² Wa / lt`, which has to be at least
//! `ρ L² Îp² I² / (B² Pcu Ku)`: R. W. Erickson and D. Maksimovic, Fundamentals
//! of Power Electronics, chapter 14.

mod shape;
mod size;
#[cfg(test)]
mod tests;
mod wire;

pub use shape::{Drawn, Lies, Piece, Role};
pub use size::Size;
pub use wire::Strands;

pub use kangal_electro::magnetic::CoreLoss;

use crate::MachineError;
use kangal_electro::MU_0;
use std::f64::consts::{PI, TAU};
use wire::{resistivity, strands};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Duty {
    /// Holds `inductance` (H) at a steady `current` (A) with a triangle of
    /// `ripple` (A from its lowest to its highest) on top.
    Choke {
        inductance: f64,
        current: f64,
        ripple: f64,
    },
    /// From a square of the height `voltage` (V) that changes its sign to
    /// one of the height `out`, with the current `load` (A, effective).
    Transformer { voltage: f64, out: f64, load: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub duty: Duty,
    /// Hz.
    pub frequency: f64,
    /// The highest flux density there may be, V·s/mm².
    pub flux: f64,
    /// Of the core without a gap, over that of empty space.
    pub permeability: f64,
    pub loss: CoreLoss,
    /// The part of the window that is metal.
    pub filled: f64,
    /// °C of the air around, and K it may get warmer.
    pub around: f64,
    pub warmer: f64,
    /// `None`: the smallest one of our own row that does it.
    pub size: Option<Size>,
}

/// One of the coils.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coil {
    pub turns: usize,
    pub wire: Strands,
    /// Ω, steady, when warm.
    pub resistance: f64,
    /// How many times more it resists the alternating part of its current.
    pub factor: f64,
    /// From where to where it reaches out of the leg, mm.
    pub out: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub size: Size,
    pub coils: Vec<Coil>,
    /// mm, in the middle leg; 0: none.
    pub gap: f64,
    /// The highest flux density, V·s/mm².
    pub flux: f64,
    /// H, seen from the first coil.
    pub inductance: f64,
    /// H, of a transformer.
    pub leakage: Option<f64>,
    /// W.
    pub copper: f64,
    pub core: f64,
    /// K over the air.
    pub warmer: f64,
}

/// Between a coil, the core and another coil: this part of the width of the
/// window, a rule of ours.
const CLEAR: f64 = 0.05;
/// A gap wider than this part of the height of the leg on one side of it is
/// beyond the formula for its bulge.
const WIDEST: f64 = 0.2;

impl Asked {
    fn check(&self) -> Result<(), MachineError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let duty = match self.duty {
            Duty::Choke {
                inductance,
                current,
                ripple,
            } => good(inductance) && current >= 0.0 && good(ripple) && current.is_finite(),
            Duty::Transformer { voltage, out, load } => good(voltage) && good(out) && good(load),
        };
        let all = [self.frequency, self.flux, self.filled, self.warmer];
        let loss = [
            self.loss.frequency,
            self.loss.flux,
            self.loss.powers[0],
            self.loss.powers[1],
        ];
        let is_usable = duty
            && all.into_iter().chain(loss).all(good)
            && self.permeability >= 1.0
            && self.permeability.is_finite()
            && self.filled <= 0.9
            && self.loss.density >= 0.0
            && self.loss.density.is_finite()
            && self.around > -100.0
            && self.around.is_finite()
            && self.size.is_none_or(|s| s.is_usable());
        match is_usable {
            true => Ok(()),
            false => MachineError::refuse(
                "a value is not above 0, or more of the window is asked for than round wire fills",
            ),
        }
    }

    /// On a core of one size.
    fn on(&self, size: Size) -> Result<Found, String> {
        match self.duty {
            Duty::Choke {
                inductance,
                current,
                ripple,
            } => self.choke(size, inductance, [current, ripple]),
            Duty::Transformer { voltage, out, load } => {
                self.transformer(size, [voltage, out], load)
            }
        }
    }

    /// How much more a flux density that rises and falls along straight lines
    /// loses than a sine with the same peak, by the way it changes at each moment
    /// (K. Venkatachalam and others, COMPEL 2002).
    fn of_triangle(&self) -> f64 {
        triangle(self.loss.powers[0])
    }

    fn choke(
        &self,
        size: Size,
        inductance: f64,
        [current, ripple]: [f64; 2],
    ) -> Result<Found, String> {
        let peak = current + 0.5 * ripple;
        let swing = ripple / 12f64.sqrt();
        let effective = current.hypot(swing);
        // Half of the heat for the copper, half for the core.
        let heat = 0.5 * size.heat_at(self.around, self.warmer);
        let asked = resistivity(self.around + self.warmer)
            * (inductance * peak * effective / self.flux).powi(2)
            / (heat * self.filled);
        if size.number() < asked {
            return Err("its window or its section is too small for the current".into());
        }
        let section = size.section();
        let turns = whole(inductance * peak / (self.flux * section));
        let n = turns as f64;
        let Some(gap) = self.gap(size, n * n / inductance) else {
            return Err(
                "no gap gives the inductance: the core leads the flux too badly, or the gap \
                        would be too wide"
                    .into(),
            );
        };
        let coil = |celsius| {
            let out = [CLEAR * size.wide, (1.0 - CLEAR) * size.wide];
            let one = self.coil(size, turns, 1.0, out, celsius);
            let factor = one
                .wire
                .factor(self.frequency, celsius, n, size.coil_height());
            Coil { factor, ..one }
        };
        // Its flux swings about a steady one.
        let flux = inductance * peak / (n * section);
        let core = self.core(size, flux * 0.5 * ripple / peak);
        let state = |celsius| {
            let c = coil(celsius);
            let copper = c.resistance * (current * current + c.factor * swing * swing);
            (vec![c], copper)
        };
        let (coils, copper, warmer) = self.settled(size, core, &state)?;
        Ok(Found {
            size,
            coils,
            gap,
            flux,
            inductance,
            leakage: None,
            copper,
            core,
            warmer,
        })
    }

    fn transformer(
        &self,
        size: Size,
        [voltage, out]: [f64; 2],
        load: f64,
    ) -> Result<Found, String> {
        // V·s of one half of the period.
        let pushed = voltage / (2.0 * self.frequency);
        let first = load * out / voltage;
        let section = size.section();
        // Both coils seen from the first, at the warmth allowed.
        let copper =
            resistivity(self.around + self.warmer) * size.turn() * (pushed * 2.0 * first).powi(2)
                / (4.0 * self.filled * size.window() * section * section);
        let of_flux = self.loss.powers[1];
        let core = self.core(size, 1.0);
        let best = best_swing(copper, core, of_flux).min(self.flux);
        let turns = whole(pushed / (2.0 * section * best));
        let others = (turns as f64 * out / voltage).round().max(1.0) as usize;
        let flux = pushed / (2.0 * section * turns as f64);
        let core = self.core(size, flux);
        let (near, far) = (CLEAR * size.wide, (1.0 - CLEAR) * size.wide);
        let middle = 0.5 * size.wide;
        let half = 0.5 * CLEAR * size.wide;
        let ways = [[near, middle - half], [middle + half, far]];
        let currents = [first, load];
        let state = |celsius| {
            let of = |i: usize| {
                let n = [turns, others][i];
                let one = self.coil(size, n, 0.5, ways[i], celsius);
                let factor = one.wire.factor_of_square(
                    self.frequency,
                    celsius,
                    n as f64,
                    size.coil_height(),
                );
                Coil { factor, ..one }
            };
            let coils = vec![of(0), of(1)];
            let heat = coils.iter().zip(currents);
            let heat = heat.map(|(c, i)| c.resistance * c.factor * i * i).sum();
            (coils, heat)
        };
        let (coils, copper, warmer) = self.settled(size, core, &state)?;
        let n = turns as f64;
        let insulation = 2.0 * half;
        let thick: f64 = ways.iter().map(|w| w[1] - w[0]).sum();
        Ok(Found {
            size,
            coils,
            gap: 0.0,
            flux,
            inductance: n * n * MU_0 * self.permeability * section / size.way(),
            leakage: Some(
                MU_0 * n * n * size.turn() / size.coil_height() * (insulation + thick / 3.0),
            ),
            copper,
            core,
            warmer,
        })
    }

    /// `turns` in a part of the window.
    fn coil(&self, size: Size, turns: usize, part: f64, out: [f64; 2], celsius: f64) -> Coil {
        let n = turns as f64;
        let metal = self.filled * size.window() * part / n;
        let wire = strands(metal, self.frequency, celsius, n, size.coil_height());
        Coil {
            turns,
            wire,
            resistance: resistivity(celsius) * n * size.turn() / metal,
            factor: 1.0,
            out,
        }
    }

    /// W of the core with a flux density that runs along straight lines up to
    /// `flux` and down to its opposite.
    fn core(&self, size: Size, flux: f64) -> f64 {
        size.volume() * self.of_triangle() * self.loss.at(self.frequency, flux)
    }

    /// Goes on until the warmth fits the heat.
    fn settled(
        &self,
        size: Size,
        core: f64,
        state: &dyn Fn(f64) -> (Vec<Coil>, f64),
    ) -> Result<(Vec<Coil>, f64, f64), String> {
        let mut warmer = self.warmer;
        for _ in 0..30 {
            let (coils, copper) = state(self.around + warmer);
            let Some(next) = size.warmth(self.around, core + copper) else {
                break;
            };
            if (next - warmer).abs() < 0.1 {
                return match next <= self.warmer + 0.1 {
                    true => Ok((coils, copper, next)),
                    false => Err(format!(
                        "it gets {next:.0} K warmer than the air: {copper:.2} W in the copper, \
                         {core:.2} W in the core"
                    )),
                };
            }
            warmer = next;
        }
        Err("its heat runs away: the warmer the wire, the more it makes".into())
    }

    /// mm of gap with which a core has the reluctance `asked`, 1/H.
    fn gap(&self, size: Size, asked: f64) -> Option<f64> {
        let core = size.way() / (MU_0 * self.permeability * size.section());
        let left = |gap: f64| 1.0 / size.over_gap(gap) - (asked - core);
        let (mut low, mut high) = (1e-6 * size.high, WIDEST * 0.5 * size.high);
        if left(low) > 0.0 || left(high) < 0.0 {
            return None;
        }
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            match left(middle) > 0.0 {
                true => high = middle,
                false => low = middle,
            }
        }
        Some(0.5 * (low + high))
    }
}

/// Turns, at least one; a hair above a whole number is that number.
fn whole(turns: f64) -> usize {
    (turns - 1e-6).ceil().max(1.0) as usize
}

/// The flux density at which copper `copper / B²` and core `core · B^power`
/// make the least heat together.
fn best_swing(copper: f64, core: f64, power: f64) -> f64 {
    (2.0 * copper / (power * core)).powf(1.0 / (power + 2.0))
}

/// The loss of a triangle over that of a sine with the same peak, `power`: that
/// of the frequency.
fn triangle(power: f64) -> f64 {
    const PARTS: usize = 2000;
    let step = TAU / PARTS as f64;
    let sum: f64 = (0..PARTS)
        .map(|i| ((i as f64 + 0.5) * step).cos().abs().powf(power) * step)
        .sum();
    4f64.powf(power) / (TAU.powf(power - 1.0) * sum)
}

/// The smallest cores that do what is `asked`, at most three, or why none does.
pub fn wound_core(asked: &Asked) -> Result<Vec<Found>, MachineError> {
    asked.check()?;
    if let Some(size) = asked.size {
        return match asked.on(size) {
            Ok(found) => Ok(vec![found]),
            Err(why) => MachineError::refuse(format!("This core does not do it: {why}")),
        };
    }
    let mut why = String::new();
    let mut out = Vec::new();
    for size in Size::row() {
        match asked.on(size) {
            Ok(found) => out.push(found),
            Err(own) => why = own,
        }
        if out.len() == 3 {
            break;
        }
    }
    match out.is_empty() {
        true => MachineError::refuse(format!(
            "No core of the row does it. Of the largest one: {why}"
        )),
        false => Ok(out),
    }
}

/// The way around a corner between two pieces, over the sum of their widths:
/// a quarter of a circle through the middle of both.
const CORNER: f64 = PI / 8.0;
