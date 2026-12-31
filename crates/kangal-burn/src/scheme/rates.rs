// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast the steps of a scheme go, forth and back, and how that follows each gas.
//! Fall-off after Troe, with the numbers 0.4, 0.67, 0.75, 1.27 and 0.14 as R. G. Gilbert and
//! others gave them in 1983.

use super::Scheme;
use crate::gas::R;

/// The pressure the entropies of scheme files belong to: 1 atm, Pa.
const STANDARD: f64 = 101_325.0;

/// `factor` T^`power` exp(-`cold` / T).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrhenius {
    /// For amounts in mol/m³ and rates in mol/(m³ s).
    pub factor: f64,
    pub power: f64,
    /// The energy it takes over the gas constant, K.
    pub cold: f64,
}

/// How far a rate stays below that of a simple fall-off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Troe {
    pub share: f64,
    /// K
    pub third: f64,
    pub first: f64,
    pub second: Option<f64>,
}

/// A rate that grows with the pressure until it reaches that of the step.
#[derive(Clone, Debug, PartialEq)]
pub struct FallOff {
    /// At low pressure.
    pub low: Arrhenius,
    /// `None`: the simple one.
    pub shape: Option<Troe>,
}

/// Any other gas the step needs, to carry off its heat or to bring it.
#[derive(Clone, Debug, PartialEq)]
pub enum Third {
    None,
    /// So many times each gas counts.
    Any(Vec<f64>),
    FallOff(FallOff, Vec<f64>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Back {
    /// It does not go back.
    None,
    /// As fast as equilibrium asks.
    Balance,
    Own(Arrhenius),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// As the file writes it.
    pub text: String,
    /// The place of each gas and its mol.
    pub takes: Vec<(usize, f64)>,
    pub makes: Vec<(usize, f64)>,
    pub forth: Arrhenius,
    pub back: Back,
    pub third: Third,
}

impl Arrhenius {
    pub fn at(&self, t: f64) -> f64 {
        self.factor * t.powf(self.power) * (-self.cold / t).exp()
    }
}

impl Troe {
    /// The share at the middle of the fall-off.
    fn middle(&self, t: f64) -> f64 {
        (1.0 - self.share) * (-t / self.third).exp()
            + self.share * (-t / self.first).exp()
            + self.second.map_or(0.0, |s| (-s / t).exp())
    }

    /// `over`: the low rate over the high one.
    fn at(&self, over: f64, t: f64) -> f64 {
        let middle = self.middle(t).max(f64::MIN_POSITIVE).log10();
        let c = -0.4 - 0.67 * middle;
        let n = 0.75 - 1.27 * middle;
        let x = over.max(f64::MIN_POSITIVE).log10() + c;
        10f64.powf(middle / (1.0 + (x / (n - 0.14 * x)).powi(2)))
    }
}

impl FallOff {
    /// With `third` mol/m³ of other gas; `high`: the rate at high pressure. Also the low rate
    /// over the high one.
    pub fn at(&self, high: f64, third: f64, t: f64) -> (f64, f64) {
        let over = self.low.at(t) * third / high;
        let shape = self.shape.map_or(1.0, |s| s.at(over, t));
        (high * over / (1.0 + over) * shape, over)
    }
}

/// The amounts of a side to their orders, multiplied.
fn product(side: &[(usize, f64)], held: &[f64]) -> f64 {
    side.iter().map(|(g, n)| to(held[*g], *n)).product()
}

fn to(amount: f64, order: f64) -> f64 {
    match order {
        1.0 => amount,
        2.0 => amount * amount,
        n => amount.powf(n),
    }
}

/// How `product` follows the gas in place `i` of the side.
fn follows(side: &[(usize, f64)], held: &[f64], i: usize) -> f64 {
    let rest = side.iter().enumerate().filter(|(k, _)| *k != i);
    let rest: f64 = rest.map(|(_, (g, n))| to(held[*g], *n)).product();
    let (g, n) = side[i];
    let own = match (n, held[g] > 0.0) {
        (1.0, _) => 1.0,
        (_, true) => n * held[g].powf(n - 1.0),
        (_, false) => 0.0,
    };
    own * rest
}

/// A round of all steps at one temperature: the rates forth and back without the amounts.
struct Speeds {
    forth: f64,
    back: f64,
    /// Amount of other gas the rate is multiplied by.
    times: f64,
    /// How the logarithm of the rate follows other gas, m³/mol.
    grows: f64,
}

impl Step {
    /// How the gases change with it, mol of each.
    pub fn changes(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        let takes = self.takes.iter().map(|(g, n)| (*g, -n));
        takes.chain(self.makes.iter().copied())
    }

    fn speeds(&self, t: f64, held: &[f64], free: &[f64]) -> Speeds {
        let around = |helps: &[f64]| -> f64 { helps.iter().zip(held).map(|(e, c)| e * c).sum() };
        let high = self.forth.at(t);
        let (forth, times, grows) = match &self.third {
            Third::None => (high, 1.0, 0.0),
            Third::Any(helps) => {
                let m = around(helps);
                (high, m, if m > 0.0 { 1.0 / m } else { 0.0 })
            }
            Third::FallOff(f, helps) => {
                let m = around(helps);
                let (k, over) = f.at(high, m, t);
                // The shape hardly follows it.
                (
                    k,
                    1.0,
                    if m > 0.0 {
                        1.0 / (m * (1.0 + over))
                    } else {
                        0.0
                    },
                )
            }
        };
        let back = match &self.back {
            Back::None => 0.0,
            Back::Own(own) => own.at(t),
            Back::Balance => {
                let (mut goes, mut more) = (0.0, 0.0);
                for (g, n) in self.changes() {
                    goes += n * free[g];
                    more += n;
                }
                forth * goes.exp() * (STANDARD / (R * t)).powf(-more)
            }
        };
        Speeds {
            forth,
            back,
            times,
            grows,
        }
    }
}

impl Scheme {
    fn free(&self, t: f64) -> Vec<f64> {
        self.gases.iter().map(|g| g.free(t)).collect()
    }

    /// How fast each step goes, less what goes back, mol/(m³ s). `held`: mol/m³ of each gas,
    /// none below nothing.
    pub fn goes(&self, t: f64, held: &[f64]) -> Vec<f64> {
        let free = self.free(t);
        let one = |s: &Step| {
            let k = s.speeds(t, held, &free);
            k.times * (k.forth * product(&s.takes, held) - k.back * product(&s.makes, held))
        };
        self.steps.iter().map(one).collect()
    }

    /// What of each gas comes of it, mol/(m³ s).
    pub fn made(&self, goes: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.gases.len()];
        for (s, q) in self.steps.iter().zip(goes) {
            for (g, n) in s.changes() {
                out[g] += n * q;
            }
        }
        out
    }

    /// What of each gas is made, and how that follows the amount of each, 1/s: the second by
    /// the gas that is changed, then by the gas made.
    pub(super) fn slopes(&self, t: f64, held: &[f64]) -> (Vec<f64>, Vec<Vec<f64>>) {
        let count = self.gases.len();
        let free = self.free(t);
        let mut made = vec![0.0; count];
        let mut out = vec![vec![0.0; count]; count];
        for s in &self.steps {
            let k = s.speeds(t, held, &free);
            let net = k.forth * product(&s.takes, held) - k.back * product(&s.makes, held);
            for (g, n) in s.changes() {
                made[g] += n * k.times * net;
            }
            let mut add = |by: usize, slope: f64| {
                for (g, n) in s.changes() {
                    out[by][g] += n * slope;
                }
            };
            for i in 0..s.takes.len() {
                let slope = k.times * k.forth * follows(&s.takes, held, i);
                add(s.takes[i].0, slope);
            }
            for i in 0..s.makes.len() {
                let slope = k.times * k.back * follows(&s.makes, held, i);
                add(s.makes[i].0, -slope);
            }
            if let Third::Any(helps) | Third::FallOff(_, helps) = &s.third {
                let slope = k.times * net * k.grows;
                if slope != 0.0 {
                    let known = helps.iter().enumerate().filter(|(_, e)| **e != 0.0);
                    known.for_each(|(g, e)| add(g, slope * e));
                }
            }
        }
        (made, out)
    }
}
