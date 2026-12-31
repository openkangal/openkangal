// SPDX-License-Identifier: AGPL-3.0-or-later
//! What one lot of like grains or drops does on its way, and what becomes of it: it goes along
//! with the grain that stands for it (`read/tracks/ride.rs`).

use super::breaking::{falls_apart, sheds, slowing};
use super::crowd::{Crowd, Fellow};
use super::pass::{Manner, Parcel};
use crate::read::{settling_time, slower, Chance, Hit, Leg, Rider, Strike};
use crate::{Fluid, Particle};
use glam::DVec3;
use std::f64::consts::PI;

/// A drop this much smaller than it began is gone.
const NOTHING: f64 = 0.02;
/// Of its mass a drop may dry away in one step of its own.
const BIT: f64 = 0.05;
/// What a splash that comes back keeps of its speed, square to the wall and along it.
const SPLASH: [f64; 2] = [0.5, 0.8];

/// What a lot does in one cell, in all; for each second of the spray.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Share {
    /// On the gas, N, W, kg/s.
    pub push: DVec3,
    pub heat: f64,
    pub vapour: f64,
    /// Of it in the cell at any moment, kg, and how many.
    pub held: f64,
    pub count: f64,
    pub last: Fellow,
}

/// What a lot does to a piece of a wall.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mark {
    pub bound: usize,
    /// mm³/s it eats.
    pub worn: f64,
    /// kg/s it leaves in the film.
    pub wet: f64,
}

pub(super) struct Cargo<'a> {
    manner: &'a Manner<'a>,
    fluid: Fluid,
    crowd: &'a Crowd,
    volume: &'a [f64],
    chance: Chance,
    /// kg/s, without what was stripped and still goes along.
    pub rate: f64,
    pub loose: f64,
    /// K.
    pub temperature: f64,
    pub shares: Vec<(u32, Share)>,
    pub marks: Vec<Mark>,
    pub children: Vec<Parcel>,
    /// kg/s: gone into the gas, and left on walls it came back from.
    pub dried: f64,
    pub splashed: f64,
    pub diameter: f64,
    /// Of what it began with.
    first: f64,
    /// So much stripped is set free, kg/s.
    enough: f64,
    /// It gets no warmer than this, K.
    boils: f64,
    /// How long waves have been tearing it, s.
    torn: f64,
    generation: u32,
}

impl<'a> Cargo<'a> {
    pub fn new(
        manner: &'a Manner<'a>,
        (fluid, volume): (Fluid, &'a [f64]),
        crowd: &'a Crowd,
        parcel: &Parcel,
        (seed, number, enough): (u64, u64, f64),
    ) -> Cargo<'a> {
        Cargo {
            manner,
            fluid,
            crowd,
            volume,
            // Not the row of chance its eddies take.
            chance: Chance::of(!seed ^ 0x5EED, number),
            rate: parcel.rate,
            loose: 0.0,
            temperature: parcel.temperature,
            shares: Vec::new(),
            marks: Vec::new(),
            children: Vec::new(),
            dried: 0.0,
            splashed: 0.0,
            diameter: parcel.particle.diameter,
            first: parcel.particle.diameter,
            enough,
            boils: (manner.liquid.zip(manner.warm.as_ref()))
                .map_or(f64::INFINITY, |(l, w)| l.boils_at(w.gas.pressure)),
            torn: 0.0,
            generation: parcel.generation,
        }
    }

    fn share(&mut self, cell: usize) -> &mut Share {
        let cell = cell as u32;
        if self.shares.last().is_none_or(|s| s.0 != cell) {
            self.shares.push((cell, Share::default()));
        }
        let last = self.shares.len() - 1;
        &mut self.shares[last].1
    }

    /// Heat from the gas, and what dries away. Is anything left of it?
    fn warms(&mut self, leg: &Leg, grain: &mut Particle, slip: f64) -> bool {
        let Some(warm) = &self.manner.warm else {
            return true;
        };
        let around = warm.temperature[leg.cell] + warm.zero;
        let share = warm.share.get(leg.cell).copied().unwrap_or(0.0);
        let gas = &warm.gas;
        let drop = self.manner.liquid.filter(|_| self.manner.dries);
        let capacity = self
            .manner
            .liquid
            .map_or(warm.capacity, |l| l.heat_capacity);
        let mut left = leg.time;
        let (mut heat, mut vapour, mut gone) = (0.0, 0.0, false);
        while left > 0.0 {
            let d = grain.diameter;
            let mass = grain.density * PI / 6.0 * d.powi(3);
            let count = self.rate / mass;
            let reynolds = gas.density * slip * d / gas.viscosity;
            let Some(liquid) = drop else {
                // Evenly warm inside, and the gas as warm as it is all the way.
                let prandtl = gas.heat_capacity * gas.viscosity / gas.conductivity;
                let nusselt = 2.0 + 0.6 * reynolds.sqrt() * prandtl.cbrt();
                let passes = PI * d * gas.conductivity * nusselt;
                let next = around
                    + (self.temperature - around) * (-passes * left / (mass * capacity)).exp();
                heat += count * mass * capacity * (next - self.temperature);
                self.temperature = next;
                break;
            };
            let at = |t: f64| liquid.dries(gas, (d, t), (around, share), reynolds);
            let now = at(self.temperature);
            let gains = |t: f64| {
                let own = at(t);
                own.enters - liquid.latent * own.loses
            };
            // It comes to its own temperature faster than it dries: over the step the balance
            // is a straight line about where it is.
            let rate = gains(self.temperature);
            let beside = 0.01;
            let falls = ((gains(self.temperature - beside) - rate) / beside).max(0.0);
            let step = match now.loses > 0.0 {
                true => left.min(BIT * mass / now.loses),
                false => left,
            };
            let holds = mass * capacity;
            let grows = match falls * step > 1e-9 * holds {
                true => rate / falls * -(-falls * step / holds).exp_m1(),
                false => rate * step / holds,
            };
            let next = (self.temperature + grows).min(self.boils.max(self.temperature));
            // The square of the diameter falls evenly while nothing else changes.
            let square = d * d - 4.0 * now.loses * step / (PI * d * grain.density);
            gone = square <= (NOTHING * self.first).powi(2);
            let small = if gone { 0.0 } else { square.sqrt() };
            let after = grain.density * PI / 6.0 * small.powi(3);
            heat += count * (holds * (next - self.temperature) + liquid.latent * (mass - after));
            vapour += count * (mass - after);
            self.temperature = next;
            grain.diameter = small;
            self.rate = count * after;
            left -= step;
            if gone {
                break;
            }
        }
        self.dried += vapour;
        let own = self.share(leg.cell);
        own.heat -= heat;
        own.vapour += vapour;
        !gone
    }

    fn breaks(&mut self, leg: &Leg, grain: &mut Particle, velocity: DVec3) {
        let Some(liquid) = (self.manner.liquid).filter(|_| self.manner.breaks) else {
            return;
        };
        if self.generation >= Parcel::GENERATIONS {
            return;
        }
        let gas = self.fluid.density;
        let slip = leg.around - velocity;
        if let Some(s) = sheds(&liquid, grain.density, gas, grain.diameter, slip.length()) {
            let next = s.child + (grain.diameter - s.child) * (-leg.time / s.lasts).exp();
            let taken = self.rate * (1.0 - (next / grain.diameter).powi(3));
            self.rate -= taken;
            self.loose += taken;
            grain.diameter = next;
            if self.loose > self.enough {
                self.sets_free(leg, grain, velocity, s.child);
            }
        }
        let settles = settling_time(grain, &self.fluid) / slower(grain, &self.fluid, slip.length());
        let pull = slowing(leg.weight, slip, settles, velocity);
        match falls_apart(&liquid, grain.density, gas, pull) {
            Some([wave, lasts]) if wave < grain.diameter => {
                self.torn += leg.time;
                if self.torn > lasts {
                    // So many of the same size, together as heavy.
                    grain.diameter /= (grain.diameter / wave).cbrt();
                    self.torn = 0.0;
                }
            }
            _ => self.torn = 0.0,
        }
    }

    /// What was stripped goes its own way from here.
    fn sets_free(&mut self, leg: &Leg, grain: &Particle, velocity: DVec3, diameter: f64) {
        self.children.push(Parcel {
            start: leg.at,
            velocity: Some(velocity),
            particle: Particle { diameter, ..*grain },
            temperature: self.temperature,
            rate: self.loose,
            generation: self.generation + 1,
        });
        self.loose = 0.0;
    }

    /// Two that touch become one when they meet softly. The lot stays as heavy: it stands for
    /// fewer drops, each with the mass, speed and heat of both.
    fn joins(&mut self, leg: &Leg, grain: &mut Particle, velocity: &mut DVec3) {
        let Some((liquid, softly)) = self.manner.liquid.zip(self.manner.joins) else {
            return;
        };
        let Some((other, count)) = self.crowd.meets(leg.cell, &mut self.chance) else {
            return;
        };
        let (a, b) = (grain.diameter, other.diameter);
        let apart = (other.velocity - *velocity).length();
        let touches = PI / 4.0 * (a + b).powi(2) * apart * leg.time * count;
        let weber = grain.density * apart * apart * a.min(b) / liquid.tension;
        if self.chance.part() * self.volume[leg.cell] > touches || weber >= softly {
            return;
        }
        let part = b.powi(3) / (a.powi(3) + b.powi(3));
        *velocity = velocity.lerp(other.velocity, part);
        self.temperature += (other.temperature - self.temperature) * part;
        grain.diameter = (a.powi(3) + b.powi(3)).cbrt();
        self.first = self.first.max(grain.diameter);
    }
}

impl Rider for Cargo<'_> {
    fn flown(&mut self, leg: &Leg, mut grain: Particle) -> Option<(Particle, DVec3)> {
        let rate = self.rate + self.loose;
        // The gas gets back what the drag gave the grains.
        let gained = leg.after - leg.before - leg.weight * leg.time;
        let mass = grain.density * PI / 6.0 * grain.diameter.powi(3);
        let count = self.rate / mass * leg.time;
        let last = Fellow {
            diameter: grain.diameter,
            velocity: leg.after,
            temperature: self.temperature,
        };
        let own = self.share(leg.cell);
        own.push -= gained * rate;
        own.held += rate * leg.time;
        own.count += count;
        own.last = last;
        let slip = (leg.around - 0.5 * (leg.before + leg.after)).length();
        let mut velocity = leg.goes;
        if !self.warms(leg, &mut grain, slip) {
            self.diameter = 0.0;
            if self.loose > 0.0 {
                let diameter = NOTHING * self.first;
                self.sets_free(leg, &grain, velocity, diameter);
            }
            return None;
        }
        self.breaks(leg, &mut grain, velocity);
        self.joins(leg, &mut grain, &mut velocity);
        self.diameter = grain.diameter;
        Some((grain, velocity))
    }

    fn struck(&mut self, hit: &Hit, grain: &Particle, strike: Strike) -> Option<DVec3> {
        let whole = self.rate + self.loose;
        let speed = hit.velocity.length();
        let square = hit.velocity.dot(hit.out).max(0.0);
        let mut mark = Mark {
            bound: hit.bound,
            worn: 0.0,
            wet: 0.0,
        };
        if let (Some(w), true) = (self.manner.wear, speed > 0.0) {
            mark.worn = whole * w.eats(speed, grain.diameter, square / speed);
        }
        let mut after = strike.after(hit.velocity, hit.out);
        if let (Strike::Wets { splashes, thrown }, Some(l)) = (strike, self.manner.liquid) {
            let weber = grain.density * square * square * grain.diameter / l.tension;
            mark.wet = whole;
            if weber > splashes && thrown > 0.0 {
                mark.wet = whole * (1.0 - thrown);
                self.splashed += mark.wet;
                self.rate *= thrown;
                self.loose *= thrown;
                let [square, along] = SPLASH;
                after = Strike::Bounces { square, along }.after(hit.velocity, hit.out);
            }
        }
        if mark.worn > 0.0 || mark.wet > 0.0 {
            self.marks.push(mark);
        }
        after
    }
}
