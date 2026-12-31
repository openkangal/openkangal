// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas that leaves a room through a sharp hole: as fast as sound at most,
//! slower where the pressures come near each other. Design:
//! `docs/design/closed-rooms.md`, "Hole".

/// A hole to the outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    /// mm².
    pub area: f64,
    /// The part of it the jet fills: 0.6 behind a sharp edge.
    pub share: f64,
    /// Of the gas when the room is closed, and of the air outside, K.
    pub warmth: f64,
    /// Its gas constant, J/(kg K): 287.05 for air.
    pub gas: f64,
}

/// J/(kg K) in mm²/(s² K).
const PER_KG: f64 = 1e6;
/// The exponent of a gas that flows through the hole in no time, where the
/// room itself keeps its warmth.
const QUICK: f64 = 1.4;
/// No small step takes more of the mass than this.
pub const MOST_LOST: f64 = 0.05;
/// So many small steps are made of one at most.
const MOST_PARTS: f64 = 10_000.0;

impl Hole {
    pub fn check(&self) -> Result<(), &'static str> {
        let positive = |v: f64| v > 0.0 && v.is_finite();
        if !positive(self.area) || !positive(self.warmth) || !positive(self.gas) {
            return Err("a hole needs an area, a temperature and a gas constant above zero");
        }
        match self.share > 0.0 && self.share <= 1.0 {
            true => Ok(()),
            false => Err("the part of the hole the jet fills must be above 0 and at most 1"),
        }
    }

    /// The mass that flows in a second, t, from a room under `from` with a gas
    /// of `warmth` to one under `to`, the lower pressure.
    fn flows(&self, ratio: f64, from: f64, to: f64, warmth: f64) -> f64 {
        if from <= to || warmth <= 0.0 {
            return 0.0;
        }
        let k = ratio;
        let sound = (2.0 / (k + 1.0)).powf(k / (k - 1.0));
        let x = (to / from).max(sound);
        let part = x.powf(2.0 / k) - x.powf((k + 1.0) / k);
        let speed = (2.0 * k / (k - 1.0) * part.max(0.0)).sqrt();
        self.share * self.area * from / (self.gas * PER_KG * warmth).sqrt() * speed
    }
}

/// The gas in a room with a hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    /// 1: it keeps its warmth. Above: it keeps its heat.
    ratio: f64,
    hole: Hole,
    volume: f64,
    /// t.
    mass: f64,
    /// Of a gas that keeps its heat the energy in it, N mm.
    energy: f64,
    first: f64,
}

impl Gas {
    /// Of a room closed under `pressure`, absolute.
    pub fn new(ratio: f64, hole: Hole, pressure: f64, volume: f64) -> Gas {
        let mass = pressure * volume / (hole.gas * PER_KG * hole.warmth);
        Gas {
            ratio,
            hole,
            volume,
            mass,
            energy: match ratio > 1.0 {
                true => pressure * volume / (ratio - 1.0),
                false => 0.0,
            },
            first: mass,
        }
    }

    fn keeps_heat(&self) -> bool {
        self.ratio > 1.0
    }

    /// K.
    pub fn warmth(&self) -> f64 {
        match self.keeps_heat() && self.mass > 0.0 {
            true => (self.ratio - 1.0) * self.energy / (self.mass * self.hole.gas * PER_KG),
            false => self.hole.warmth,
        }
    }

    /// Absolute.
    pub fn pressure(&self) -> f64 {
        match self.keeps_heat() {
            true => (self.ratio - 1.0) * self.energy / self.volume,
            false => self.mass * self.hole.gas * PER_KG * self.hole.warmth / self.volume,
        }
    }

    /// As [`super::Answer::firm`], with the gas that is in it now.
    pub fn firm(&self) -> f64 {
        self.ratio * self.pressure() / self.volume
    }

    /// The part of the gas that has left.
    pub fn lost(&self) -> f64 {
        1.0 - self.mass / self.first
    }

    /// What mass and energy gain in a second while the volume grows by `grows`.
    fn gains(&self, outside: f64, grows: f64) -> [f64; 2] {
        let k = if self.keeps_heat() { self.ratio } else { QUICK };
        let (p, own) = (self.pressure(), self.warmth());
        let out = self.hole.flows(k, p, outside, own);
        let into = self.hole.flows(k, outside, p, self.hole.warmth);
        let carried = k / (k - 1.0) * self.hole.gas * PER_KG;
        let heat = carried * (into * self.hole.warmth - out * own);
        [into - out, heat - p * grows]
    }

    fn moved(&self, [mass, energy]: [f64; 2], time: f64, volume: f64) -> Gas {
        Gas {
            mass: (self.mass + time * mass).max(0.0),
            energy: (self.energy + time * energy).max(0.0),
            volume,
            ..*self
        }
    }

    /// Goes on for `time` s while the volume goes to `volume`, evenly. `false`
    /// when the hole empties the room faster than that can be followed.
    pub fn go_on(&mut self, volume: f64, time: f64, outside: f64) -> bool {
        if time <= 0.0 {
            self.volume = volume;
            return true;
        }
        let grows = (volume - self.volume) / time;
        let [rate, _] = self.gains(outside, grows);
        let parts = (rate.abs() * time / (MOST_LOST * self.mass))
            .ceil()
            .max(1.0);
        if !(parts <= MOST_PARTS && volume > 0.0) {
            return false;
        }
        let step = time / parts;
        let from = self.volume;
        for i in 0..parts as usize {
            let at = |part: f64| from + grows * step * (i as f64 + part);
            let half = self.moved(self.gains(outside, grows), 0.5 * step, at(0.5));
            *self = self.moved(half.gains(outside, grows), step, at(1.0));
        }
        self.pressure().is_finite()
    }
}
