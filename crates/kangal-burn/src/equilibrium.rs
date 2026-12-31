// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a gas turns into when it has all the time it wants: the mixture of its atoms
//! with the least free energy. The steps follow S. Gordon and B. J. McBride, "Computer
//! Program for Calculation of Complex Chemical Equilibrium Compositions and
//! Applications, I. Analysis", NASA RP-1311, 1994, chapters 2 and 3: Newton's method
//! for the logarithms of the amounts, reduced to one unknown for each element.
//! Soot and liquid water are not among the gases.

use crate::gas::{Element, Gas, HOTTEST, R};
use crate::solve::solve;
use crate::{BurnError, Mixture};

/// The pressure the entropies are given at, Pa.
const BAR: f64 = 1e5;
/// Logarithm of the share below which a gas counts as a trace.
const TRACE: f64 = -18.420_681;
const ROUNDS: usize = 400;

/// A mixture at rest with itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settled {
    pub mixture: Mixture,
    /// K
    pub temperature: f64,
    /// Pa
    pub pressure: f64,
}

/// `fed` at this temperature and pressure.
pub fn at_temperature(
    fed: &Mixture,
    temperature: f64,
    pressure: f64,
) -> Result<Settled, BurnError> {
    if !(200.0..=HOTTEST).contains(&temperature) {
        return Err(BurnError::BadInput("the temperature"));
    }
    settle(fed, pressure, temperature, None)
}

/// `fed` when it holds this enthalpy, J, and gives none away.
pub fn at_enthalpy(fed: &Mixture, enthalpy: f64, pressure: f64) -> Result<Settled, BurnError> {
    settle(fed, pressure, 3000.0, Some(enthalpy))
}

/// The state of the rounds: logarithms of the amounts, in mol for one mol of `fed`.
struct Seeking {
    gases: Vec<Gas>,
    elements: Vec<Element>,
    /// mol of each element.
    given: Vec<f64>,
    amounts: Vec<f64>,
    all: f64,
    temperature: f64,
    pressure: f64,
    /// J, when the temperature is sought too.
    enthalpy: Option<f64>,
}

/// How the logarithms change in a round.
struct Step {
    amounts: Vec<f64>,
    all: f64,
    temperature: f64,
}

fn settle(
    fed: &Mixture,
    pressure: f64,
    temperature: f64,
    enthalpy: Option<f64>,
) -> Result<Settled, BurnError> {
    let amount = fed.amount();
    if !(pressure > 0.0 && pressure.is_finite()) {
        return Err(BurnError::BadInput("the pressure"));
    }
    if !(amount > 0.0 && amount.is_finite()) {
        return Err(BurnError::BadInput("the amount of gas"));
    }
    let mut s = Seeking::new(fed, amount, pressure, temperature);
    s.enthalpy = enthalpy.map(|h| h / amount);
    for _ in 0..ROUNDS {
        let step = s.step().ok_or(BurnError::NotSettled)?;
        let part = s.part(&step);
        s.take(&step, part);
        if part == 1.0 && s.is_settled(&step) {
            return s.settled(amount);
        }
    }
    Err(BurnError::NotSettled)
}

impl Seeking {
    fn new(fed: &Mixture, amount: f64, pressure: f64, temperature: f64) -> Seeking {
        let elements: Vec<Element> = (Element::ALL.into_iter())
            .filter(|e| fed.atoms(*e) > 0.0)
            .collect();
        let absent = |g: &Gas| {
            (Element::ALL.into_iter()).any(|e| g.atoms(e) > 0.0 && !elements.contains(&e))
        };
        let gases: Vec<Gas> = Gas::ALL.into_iter().filter(|g| !absent(g)).collect();
        // All alike at first, a tenth of a mol together for each gram: as in the report.
        let all: f64 = 1.0;
        Seeking {
            amounts: vec![(all / gases.len() as f64).ln(); gases.len()],
            all: all.ln(),
            given: elements.iter().map(|e| fed.atoms(*e) / amount).collect(),
            gases,
            elements,
            temperature,
            pressure,
            enthalpy: None,
        }
    }

    /// Newton's step for all logarithms.
    fn step(&self) -> Option<Step> {
        let (t, k) = (self.temperature, self.elements.len());
        let heat_sought = self.enthalpy.is_some();
        let size = k + 1 + usize::from(heat_sought);
        let mut rows = vec![vec![0.0; size + 1]; size];
        let over = (self.pressure / BAR).ln() - self.all;
        // Enthalpy over RT, and free energy over RT.
        let known: Vec<[f64; 2]> = (self.gases.iter().zip(&self.amounts))
            .map(|(g, ln)| {
                let warm = g.enthalpy(t) / (R * t);
                [warm, warm - g.entropy(t) / R + ln + over]
            })
            .collect();
        let atoms = |g: Gas| -> Vec<f64> { self.elements.iter().map(|e| g.atoms(*e)).collect() };
        let (mut sum, mut holds) = (0.0, 0.0);
        for ((g, ln), [warm, free]) in self.gases.iter().zip(&self.amounts).zip(&known) {
            let n = ln.exp();
            // The factors of this gas in each equation: its atoms, 1, its heat.
            let mut own = atoms(*g);
            own.push(1.0);
            if heat_sought {
                own.push(*warm);
            }
            for (row, a) in rows.iter_mut().zip(&own) {
                for (to, b) in row.iter_mut().zip(&own) {
                    *to += n * a * b;
                }
                row[size] += n * a * free;
            }
            for (row, a) in rows.iter_mut().zip(&own).take(k) {
                row[size] -= n * a;
            }
            sum += n;
            holds += n * warm;
            if heat_sought {
                rows[k + 1][k + 1] += n * g.heat_capacity(t) / R;
            }
        }
        for (row, given) in rows.iter_mut().zip(&self.given) {
            row[size] += given;
        }
        let all = self.all.exp();
        rows[k][k] = sum - all;
        rows[k][size] += all - sum;
        if let Some(h) = self.enthalpy {
            rows[k + 1][size] += h / (R * t) - holds;
        }
        let found = solve(rows)?;
        let warmer = if heat_sought { found[k + 1] } else { 0.0 };
        let amounts = (self.gases.iter().zip(&known))
            .map(|(g, [warm, free])| {
                let pull: f64 = atoms(*g).iter().zip(&found).map(|(a, p)| a * p).sum();
                found[k] + pull + warm * warmer - free
            })
            .collect();
        Some(Step {
            amounts,
            all: found[k],
            temperature: warmer,
        })
    }

    /// How much of a step is taken, so that nothing grows without measure (equations
    /// 3.1 to 3.3 of the report).
    fn part(&self, step: &Step) -> f64 {
        let mut most = (5.0 * step.temperature.abs()).max(5.0 * step.all.abs());
        let mut out: f64 = 1.0;
        for (ln, change) in self.amounts.iter().zip(&step.amounts) {
            let share = ln - self.all;
            if share > TRACE {
                most = most.max(*change);
            } else if *change >= 0.0 && *change > step.all {
                // A trace may become a ten thousandth at once.
                out = out.min(((-share - 9.210_340_4) / (change - step.all)).abs());
            }
        }
        if most > 2.0 {
            out = out.min(2.0 / most);
        }
        out
    }

    fn take(&mut self, step: &Step, part: f64) {
        for (ln, change) in self.amounts.iter_mut().zip(&step.amounts) {
            // Below e^-300 of a mol nothing is felt; the logarithm stays a number.
            *ln = (*ln + part * change).max(-300.0);
        }
        self.all += part * step.all;
        let warmer = self.temperature * (part * step.temperature).exp();
        self.temperature = warmer.clamp(150.0, 1.2 * HOTTEST);
    }

    fn is_settled(&self, step: &Step) -> bool {
        let moved = (self.amounts.iter().zip(&step.amounts))
            .map(|(ln, change)| ln.exp() * change.abs())
            .fold(0.0, kangal_field::larger);
        moved < 1e-9 && step.all.abs() < 1e-9 && step.temperature.abs() < 1e-9
    }

    fn settled(&self, amount: f64) -> Result<Settled, BurnError> {
        if !(200.0..=HOTTEST).contains(&self.temperature) {
            return Err(BurnError::OutOfRange);
        }
        let mut mixture = Mixture::default();
        for (g, ln) in self.gases.iter().zip(&self.amounts) {
            mixture.mol[*g as usize] = ln.exp() * amount;
        }
        Ok(Settled {
            mixture,
            temperature: self.temperature,
            pressure: self.pressure,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2 H2O = 2 H2 + O2 and CO2 = CO + O: what the law of mass action asks for holds
    /// between the amounts found.
    #[test]
    fn the_law_of_mass_action_holds() {
        let fed = Mixture::of(&[
            (Gas::Steam, 2.0),
            (Gas::CarbonDioxide, 1.0),
            (Gas::Nitrogen, 7.0),
        ]);
        let (t, p) = (2600.0, 3e5);
        let found = at_temperature(&fed, t, p).unwrap().mixture;
        let free = |g: Gas| g.enthalpy(t) / (R * t) - g.entropy(t) / R;
        let press = |g: Gas| found.share(g) * p / BAR;
        let water = press(Gas::Hydrogen).powi(2) * press(Gas::Oxygen) / press(Gas::Steam).powi(2);
        let should = (2.0 * free(Gas::Steam) - 2.0 * free(Gas::Hydrogen) - free(Gas::Oxygen)).exp();
        assert!((water / should - 1.0).abs() < 1e-6, "{water} {should}");
        let gas = press(Gas::CarbonMonoxide) * press(Gas::OxygenAtom) / press(Gas::CarbonDioxide);
        let should =
            (free(Gas::CarbonDioxide) - free(Gas::CarbonMonoxide) - free(Gas::OxygenAtom)).exp();
        assert!((gas / should - 1.0).abs() < 1e-6, "{gas} {should}");
        for e in Element::ALL {
            assert!((found.atoms(e) - fed.atoms(e)).abs() < 1e-7, "{e:?}");
        }
    }

    /// Cold gases that have burnt stay what they are.
    #[test]
    fn nothing_falls_apart_in_the_cold() {
        let fed = Mixture::of(&[
            (Gas::Steam, 2.0),
            (Gas::CarbonDioxide, 1.0),
            (Gas::Nitrogen, 7.52),
            (Gas::Oxygen, 0.5),
        ]);
        let found = at_temperature(&fed, 500.0, 101_325.0).unwrap().mixture;
        for (a, b) in found.mol.iter().zip(fed.mol) {
            assert!((a - b).abs() < 1e-6, "{found:?}");
        }
    }

    #[test]
    fn a_warmer_gas_is_found_by_its_enthalpy() {
        let fed = Mixture::of(&[(Gas::Hydrogen, 2.0), (Gas::Oxygen, 1.0)]);
        let warm = at_temperature(&fed, 2900.0, 1e6).unwrap();
        let again = at_enthalpy(&fed, warm.mixture.enthalpy(2900.0), 1e6).unwrap();
        assert!((again.temperature - 2900.0).abs() < 1e-3);
    }
}
