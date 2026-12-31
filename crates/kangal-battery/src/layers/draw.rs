// SPDX-License-Identifier: AGPL-3.0-or-later
//! A constant current drawn from a cell known by its layers, and the
//! equivalent circuit that answers like it.

use super::electrolyte::Electrolyte;
use super::particle::Particle;
use super::{Electrode, Filled, Layers, FARADAY, GAS, MEASURED_AT};
use crate::cell::{Cell, Lag};
use crate::curve::{Curve, Map};
use crate::error::BatteryError;
use crate::HOUR;

/// Steps of a full discharge at least.
const STEPS: f64 = 1500.0;
/// Less salt than this part of what was put in: the particles no longer
/// work alike, which the model takes for granted.
const LEAST_SALT: f64 = 0.1;

/// The cell at one time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// s, Ah taken so far, V.
    pub time: f64,
    pub given: f64,
    pub voltage: f64,
    /// At rest with this charge, V.
    pub open: f64,
    /// Of the negative electrode against lithium, V.
    pub negative: f64,
    /// Least salt, as a part of what was put in.
    pub salt: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub points: Vec<Point>,
    /// Ah and J until the end voltage.
    pub given: f64,
    pub energy: f64,
    /// J of heat, without that of the entropy.
    pub heat: f64,
    /// V, over the whole time.
    pub mean: f64,
    /// The end voltage was reached; else the salt ran out before.
    pub whole: bool,
    /// Charging took the negative electrode below 0 V against lithium.
    pub plates: bool,
}

struct State<'a> {
    of: &'a Layers,
    kelvin: f64,
    negative: Particle,
    positive: Particle,
    salt: Electrolyte,
}

impl<'a> State<'a> {
    fn rested(of: &'a Layers, [x, y]: Filled, kelvin: f64) -> State<'a> {
        let even =
            |e: &Electrode, share: f64| Particle::even(e.radius, e.diffusion, share * e.places);
        State {
            of,
            kelvin,
            negative: even(&of.negative, x),
            positive: even(&of.positive, y),
            salt: Electrolyte::even(of),
        }
    }

    /// A/m² of particle surface at A/m² of cell.
    fn reacts(e: &Electrode, current: f64) -> f64 {
        current / (e.surface() * e.thickness)
    }

    fn pass(&mut self, current: f64, step: f64) {
        let [n, p] = [&self.of.negative, &self.of.positive];
        self.negative.pass(Self::reacts(n, current) / FARADAY, step);
        self.positive
            .pass(-Self::reacts(p, current) / FARADAY, step);
        self.salt.pass(current, step);
    }

    /// The voltage of an electrode against lithium, `out` of it flowing;
    /// `None`: its surface is empty or full.
    fn electrode(&self, positive: bool, current: f64) -> Option<f64> {
        let (e, particle, current) = match positive {
            true => (&self.of.positive, &self.positive, -current),
            false => (&self.of.negative, &self.negative, current),
        };
        let out = Self::reacts(e, current);
        let c = particle.surface(out / FARADAY);
        if !(c > 0.0 && c < e.places) {
            return None;
        }
        let speeds = (e.activation / GAS * (1.0 / MEASURED_AT - 1.0 / self.kelvin)).exp();
        let exchange = e.rate * speeds * self.salt.root(positive) * (c * (e.places - c)).sqrt();
        let over = 2.0 * GAS * self.kelvin / FARADAY * (0.5 * out / exchange).asinh();
        Some((e.open)(c / e.places) + over)
    }

    /// Cell and negative electrode, V.
    fn voltage(&self, current: f64) -> Option<[f64; 2]> {
        let negative = self.electrode(false, current)?;
        let positive = self.electrode(true, current)?;
        let of = self.of;
        let salt =
            2.0 * GAS * self.kelvin / FARADAY * (1.0 - of.transference) * self.salt.logarithm();
        let solid = of.negative.thickness / of.negative.conducts
            + of.positive.thickness / of.positive.conducts;
        let resistance = self.salt.resistance() + solid / 3.0 + of.contacts * of.area;
        let volts = positive - negative + salt - resistance * current;
        // Metal settles first where the electrode faces the separator.
        let thermal = GAS * self.kelvin / FARADAY;
        let rise = (self.salt).rise_at_separator(current, thermal, of.transference);
        Some([volts, negative - rise])
    }

    fn open(&self) -> f64 {
        let x = self.negative.mean() / self.of.negative.places;
        let y = self.positive.mean() / self.of.positive.places;
        self.of.open([x, y])
    }
}

/// Draws `current`, A, from a full cell until its lowest voltage, or charges
/// an empty one with a current below zero until its highest.
pub fn draw(
    of: &Layers,
    current: f64,
    kelvin: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Drawn, BatteryError> {
    let [low, high] = of.ends()?;
    if !(current != 0.0 && current.is_finite() && kelvin > 200.0 && kelvin < 400.0) {
        return BatteryError::input(
            "a current and a temperature between 200 K and 400 K are needed",
        );
    }
    let start = if current > 0.0 { high } else { low };
    let mut state = State::rested(of, start, kelvin);
    let density = current / of.area;
    let whole = of.capacity()? * HOUR / current.abs();
    let usual = (whole / STEPS).min(20.0);
    let ends = |v: f64| match current > 0.0 {
        true => v <= of.lowest,
        false => v >= of.highest,
    };
    let mut out = Drawn {
        points: Vec::new(),
        given: 0.0,
        energy: 0.0,
        heat: 0.0,
        mean: 0.0,
        whole: false,
        plates: false,
    };
    let mut time = 0.0;
    let mut step = usual / 64.0;
    let mut last = match state.voltage(density) {
        Some([v, n]) if !ends(v) => {
            out.points.push(Point {
                time,
                given: 0.0,
                voltage: v,
                open: state.open(),
                negative: n,
                salt: 1.0,
            });
            out.plates = current < 0.0 && n < 0.0;
            v
        }
        _ => {
            return Err(BatteryError::Outside(format!(
                "at {:.3} A the voltage is past its limit at once",
                current.abs()
            )))
        }
    };
    loop {
        if stopped() {
            return Err(BatteryError::Stopped);
        }
        // More than twice what it holds cannot be.
        if time > 2.0 * whole {
            return Err(BatteryError::NotSolved(
                "the voltage never reached its limit".into(),
            ));
        }
        let kept = (
            state.negative.clone(),
            state.positive.clone(),
            state.salt.clone(),
        );
        state.pass(density, step);
        let salt = state.salt.least() / of.salt;
        if salt < LEAST_SALT {
            break;
        }
        let now = state.voltage(density);
        let Some([v, n]) = now.filter(|v| !ends(v[0])) else {
            if step < 1e-3 * usual {
                out.whole = true;
                break;
            }
            (state.negative, state.positive, state.salt) = kept;
            step *= 0.5;
            continue;
        };
        time += step;
        let open = state.open();
        out.energy += 0.5 * (last + v) * current * step;
        out.heat += (open - v) * current * step;
        out.plates |= current < 0.0 && n < 0.0;
        last = v;
        out.points.push(Point {
            time,
            given: current * time / HOUR,
            voltage: v,
            open,
            negative: n,
            salt,
        });
        step = (1.3 * step).min(usual);
    }
    out.given = current * time / HOUR;
    out.mean = if time > 0.0 {
        out.energy / (current * time)
    } else {
        last
    };
    Ok(out)
}

/// The charges its resistances are worked out at.
const AT: [f64; 7] = [0.05, 0.1, 0.25, 0.4, 0.6, 0.8, 0.95];
/// A pulse, s, long enough for the salt and most of the particles.
const PULSE: f64 = 1200.0;

/// A cell that answers to pulses of a third of its capacity in an hour like
/// the layers at `kelvin`. `like` gives what the layers do not say: name,
/// heat capacity, inner thermal resistance, limits.
pub fn as_circuit(of: &Layers, kelvin: f64, like: Cell) -> Result<Cell, BatteryError> {
    let [low, high] = of.ends()?;
    let capacity = of.capacity()?;
    let current = capacity / 3.0;
    let at = |charge: f64| [0, 1].map(|k| low[k] + charge * (high[k] - low[k]));
    let open: Vec<[f64; 2]> = (0..=100)
        .map(|k| {
            let charge = (f64::from(k) / 100.0).powf(1.5);
            [charge, of.open(at(charge))]
        })
        .collect();
    let mut found: [Vec<[f64; 2]>; 3] = Default::default();
    for charge in AT {
        let mut state = State::rested(of, at(charge), kelvin);
        let density = current / of.area;
        // Near the empty end a whole pulse would take more than there is.
        let length = PULSE.min(0.6 * charge * capacity * HOUR / current);
        let drop = |s: &State| {
            let [v, _] = s.voltage(density)?;
            Some((s.open() - v) / current)
        };
        let none =
            || BatteryError::NotSolved("a pulse empties the surface of the particles".into());
        let first = drop(&state).ok_or_else(none)?;
        let steps = 400;
        let mut later = Vec::with_capacity(steps);
        for _ in 0..steps {
            state.pass(density, length / steps as f64);
            later.push(drop(&state).ok_or_else(none)?);
        }
        let slow = (later[steps - 1] - first).max(0.0);
        let reached = later.iter().position(|r| r - first >= 0.632 * slow);
        let time = (reached.unwrap_or(0) + 1) as f64 * length / steps as f64;
        let row = [first, slow, time];
        found
            .iter_mut()
            .zip(row)
            .for_each(|(all, v)| all.push([charge, v]));
    }
    let map = |points: &[[f64; 2]]| {
        let curve = Curve::new(points.to_vec());
        curve.and_then(|c| Map::new(vec![(kelvin, c)]))
    };
    let none = || BatteryError::NotSolved("the resistances of the layers".into());
    let [series, slow, time] = found.each_ref().map(|p| map(p).ok_or_else(none));
    let mut rising = open;
    for k in 1..rising.len() {
        rising[k][1] = rising[k][1].max(rising[k - 1][1]);
    }
    Ok(Cell {
        capacity,
        open: Curve::new(rising).ok_or_else(none)?,
        series: series?,
        lags: vec![Lag {
            resistance: slow?,
            time: time?,
        }],
        lowest: of.lowest,
        highest: of.highest,
        measured: None,
        ..like
    })
}
