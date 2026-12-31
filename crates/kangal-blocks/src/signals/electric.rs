// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of the electric net of a vehicle or a house: a wire that warms, a
//! fuse, a solar cell, a store capacitor. SI units.

use crate::part::{Now, Part, Turned};
use crate::BlockError;

const ZERO: f64 = 273.15;
/// J/K and A s.
const BOLTZMANN: f64 = 1.380_649e-23;
const CHARGE: f64 = 1.602_176_634e-19;

fn above_0(all: &[f64], what: &str) -> Result<(), BlockError> {
    match all.iter().all(|v| *v > 0.0 && v.is_finite()) {
        true => Ok(()),
        false => BlockError::drawn(format!("{what} are above 0")),
    }
}

/// Warmed by its current, cooled by the air; one temperature all along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    /// m² of metal, and m across with its cover.
    pub section: f64,
    pub across: f64,
    pub length: f64,
    /// Ohm m at `reference`, and how it grows, 1/K.
    pub resistivity: f64,
    pub grows: f64,
    pub reference: f64,
    /// J/(m³ K) and W/(m² K).
    pub heat: f64,
    pub film: f64,
    /// \u{b0}C; it begins with it.
    pub room: f64,
}

impl Wire {
    pub fn check(self) -> Result<Wire, BlockError> {
        let all = [
            self.section,
            self.across,
            self.length,
            self.resistivity,
            self.heat,
            self.film,
        ];
        above_0(&all, "the sizes of a wire")?;
        match self.grows >= 0.0 {
            true => Ok(self),
            false => BlockError::drawn("the resistance of a wire grows with its temperature"),
        }
    }

    /// Ohm for each m.
    fn resistance(&self, warm: f64) -> f64 {
        self.resistivity * (1.0 + self.grows * (warm - self.reference)) / self.section
    }

    /// The current from which on it warms without end, A.
    pub fn runs_away(&self) -> f64 {
        let cooled = self.film * std::f64::consts::PI * self.across;
        (cooled * self.section / (self.resistivity * self.grows)).sqrt()
    }
}

impl Part for Wire {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        2
    }

    fn states(&self) -> Vec<f64> {
        vec![self.room]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.states[0];
        out[1] = self.length * self.resistance(now.states[0]);
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        let (warm, current) = (now.states[0], now.inputs[0]);
        let made = current * current * self.resistance(warm);
        let lost = self.film * std::f64::consts::PI * self.across * (warm - self.room);
        out[0] = (made - lost) / (self.heat * self.section);
    }
}

/// Opens after the time its maker tells for a current; between two points
/// the curve is straight when both are drawn by their logarithms. Parts of
/// those times add up, and below the curve they fade.
pub struct Fuse {
    /// Current and time, by rising current.
    curve: Vec<[f64; 2]>,
    cools: f64,
}

impl Fuse {
    pub fn new(mut curve: Vec<[f64; 2]>, cools: f64) -> Result<Fuse, BlockError> {
        above_0(&curve.concat(), "currents and times of a fuse")?;
        above_0(&[cools], "the times of a fuse")?;
        curve.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let falls = |w: &[[f64; 2]]| w[1][0] > w[0][0] && w[1][1] <= w[0][1];
        match curve.len() > 1 && curve.windows(2).all(falls) {
            true => Ok(Fuse { curve, cools }),
            false => BlockError::drawn("a fuse has two points or more: more current, less time"),
        }
    }

    /// How long it bears `current`, s; none: for ever.
    pub fn bears(&self, current: f64) -> Option<f64> {
        let current = current.abs();
        if current < self.curve[0][0] {
            return None;
        }
        let at = self.curve.iter().rposition(|p| p[0] <= current)?;
        let at = at.min(self.curve.len() - 2);
        let [[i, t], [j, u]] = [self.curve[at], self.curve[at + 1]];
        let part = (current / i).ln() / (j / i).ln();
        Some(t * (u / t).powf(part))
    }
}

impl Part for Fuse {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        2
    }

    fn states(&self) -> Vec<f64> {
        vec![0.0]
    }

    /// Is it whole?
    fn memory(&self) -> Vec<f64> {
        vec![1.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.memory[0];
        out[1] = now.states[0];
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        out[0] = match (now.memory[0] > 0.0, self.bears(now.inputs[0])) {
            (false, _) => 0.0,
            (_, Some(t)) => 1.0 / t,
            (_, None) => -now.states[0] / self.cools,
        };
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let whole = now.memory[0] > 0.0;
        out.push(if whole { 1.0 - now.states[0] } else { 1.0 });
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        (now.memory[0] > 0.0 && now.states[0] >= 1.0).then(|| {
            to.memory[0] = 0.0;
            "blows"
        })
    }
}

/// A diode beside a source of light: `I = IL - I0 (exp((V + I Rs) / n) - 1) -
/// (V + I Rs) / Rsh`, with sun and temperature after De Soto and others 2006.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolarCell {
    /// A at 1000 W/m² and 25 \u{b0}C, and A/K.
    pub light: f64,
    pub by_warmth: f64,
    /// A.
    pub dark: f64,
    /// Ohm.
    pub in_row: f64,
    pub beside: f64,
    /// The number of the diode, 1 to 2.
    pub ideal: f64,
    /// Cells in a row.
    pub cells: f64,
}

impl SolarCell {
    pub fn check(self) -> Result<SolarCell, BlockError> {
        let all = [self.light, self.dark, self.beside, self.ideal, self.cells];
        above_0(&all, "the numbers of a solar cell")?;
        match self.in_row >= 0.0 && self.by_warmth.is_finite() {
            true => Ok(self),
            false => BlockError::drawn("the resistance of a solar cell is not below 0"),
        }
    }

    /// A at `voltage` over all cells, `sun` W/m², \u{b0}C.
    pub fn current(&self, voltage: f64, sun: f64, warm: f64) -> f64 {
        if !(sun > 0.0) {
            return 0.0;
        }
        const REFERENCE: f64 = 298.15;
        /// Of silicon, eV.
        const GAP: f64 = 1.121;
        let t = warm + ZERO;
        let light = sun / 1000.0 * (self.light + self.by_warmth * (t - REFERENCE));
        let gap = GAP * (1.0 - 0.000_267_7 * (t - REFERENCE));
        let lifts = CHARGE / BOLTZMANN * (GAP / REFERENCE - gap / t);
        let dark = self.dark * (t / REFERENCE).powi(3) * lifts.exp();
        let beside = self.beside * 1000.0 / sun;
        let n = self.ideal * BOLTZMANN * t / CHARGE;
        let v = voltage / self.cells;
        // It falls with the current.
        let off = |i: f64| {
            let over = v + i * self.in_row;
            light - dark * ((over / n).exp() - 1.0) - over / beside - i
        };
        let mut high = light + 1.0;
        let mut low = -1.0;
        while off(high) > 0.0 && high < 1e12 {
            high *= 2.0;
        }
        while off(low) < 0.0 && low > -1e12 {
            low *= 2.0;
        }
        for _ in 0..200 {
            let middle = 0.5 * (low + high);
            if middle <= low || middle >= high {
                break;
            }
            match off(middle) > 0.0 {
                true => low = middle,
                false => high = middle,
            }
        }
        0.5 * (low + high)
    }
}

impl Part for SolarCell {
    fn inputs(&self) -> usize {
        3
    }

    fn outputs(&self) -> usize {
        1
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.current(now.inputs[0], now.inputs[1], now.inputs[2]);
    }
}

/// A capacitor behind a resistance that gives the power it is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoreCapacitor {
    /// F, ohm, V.
    pub size: f64,
    pub resistance: f64,
    pub start: f64,
}

impl StoreCapacitor {
    pub fn check(self) -> Result<StoreCapacitor, BlockError> {
        above_0(&[self.size, self.start], "size and voltage of a capacitor")?;
        match self.resistance >= 0.0 && self.resistance.is_finite() {
            true => Ok(self),
            false => BlockError::drawn("the resistance of a capacitor is not below 0"),
        }
    }

    /// What is under the root: below 0 it cannot give the power.
    fn left(&self, now: &Now) -> f64 {
        now.states[0].powi(2) - 4.0 * self.resistance * now.inputs[0]
    }

    fn current(&self, now: &Now) -> f64 {
        2.0 * now.inputs[0] / (now.states[0] + self.left(now).max(0.0).sqrt())
    }
}

impl Part for StoreCapacitor {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        2
    }

    fn states(&self) -> Vec<f64> {
        vec![self.start]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let current = self.current(now);
        out[0] = now.states[0] - self.resistance * current;
        out[1] = current;
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        out[0] = -self.current(now) / self.size;
    }

    fn pass(&mut self, now: &Now, _settled: bool) -> Result<(), String> {
        match self.left(now) >= 0.0 && now.states[0] > 0.0 {
            true => Ok(()),
            false => Err(format!(
                "it cannot give {:.3} W any more at {:.4} s",
                now.inputs[0], now.t
            )),
        }
    }
}
