// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast fuels burn in a flame that travels. The rates of [`crate::rates`] say when
//! a gas ignites and when a flame goes out; with them a flat flame is far too slow, for
//! they were chosen with other laws for how heat and gases spread than those here. So
//! the first step has a factor of its own for a travelling flame, set for each mixture
//! so that [`super::front`] runs as fast as measured at 1 atm; warmth and pressure
//! follow from the rate and are held against other measurements in `tests/fronts.rs`,
//! from which [`FlameRange`] comes: methane at 2 to 20 atm (Foundational Fuel Chemistry
//! Model 1.0, targets fls_28 to fls_31) and with the power 1.85 of the warmth (A. A.
//! Konnov, European Combustion Meeting 2015); propane at 1 to 1.5 bar and with the
//! power 1.6 (J. Klein and O. Samimi-Abianeh, Fuel 368, 2024); hydrogen with the power
//! 1.41 (E57D24) and at 2 bar (Duva and Toulson); kerosene by its equation, and Jet A-1 at 473 K and 1, 3 and 6 bar
//! as S. Richter and others measured it (paper CSP 115, 2016, figure 4).
//!
//! Measured, at 1 atm:
//! * Methane, propane at 298 K: the fits of P. Dirrenberger and others, "Measurements of
//!   laminar flame velocity for components of natural gas", ASME paper GT2011-46312,
//!   2011, table 2.
//! * Hydrogen: NACA RM E57D24, 1957, mean of seven sources at 300 K for just enough air
//!   and for the fastest mixture; for the lean one B. C. Duva and E. Toulson, Int. J.
//!   Hydrogen Energy 47, 2022, 373 K; for the rich one K. T. Aung and others, 1997, as
//!   given by the Foundational Fuel Chemistry Model 1.0, target fls_1b.
//! * Kerosene (RP-3) at 450 K, where it is vapour: Energies 15(6), 2191, 2022, equation 6.
//!
//! Hydrogen burns as N. M. Marinov, C. K. Westbrook and W. J. Pitz, 1996, tell it in one
//! step. Kerosene has the energy of G. Freeman and A. H. Lefebvre, as given in NASA TM
//! 105940; the sum of its orders is what the measured pressure asks for, 2 - 2 0.15,
//! parted as with propane.

use crate::gas::{Gas, R};
use crate::rates::{reactions, whole, Reaction, Speed, Steps};
use crate::{Feed, Fuel};

/// A flame as measured, at 1 atm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredFlame {
    /// Fuel over what the air burns wholly: 1 / air ratio.
    pub rich: f64,
    /// K
    pub warm: f64,
    /// m/s
    pub speed: f64,
}

/// Where the speed of a flat flame was held against measurements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlameRange {
    pub air_ratio: [f64; 2],
    /// K
    pub warm: [f64; 2],
    /// Pa
    pub pressure: [f64; 2],
    /// Farthest from the measurements, as a part of them.
    pub off: f64,
}

const ATM: f64 = 101_325.0;

/// A flame, and the factor by which the first step gives its speed.
type Set = (MeasuredFlame, f64);

const fn at(rich: f64, warm: f64, speed: f64, factor: f64) -> Set {
    (MeasuredFlame { rich, warm, speed }, factor)
}

const METHANE_ONE: [Set; 10] = [
    at(0.7, 298.0, 0.1495, 17.09),
    at(0.8, 298.0, 0.2272, 21.99),
    at(0.9, 298.0, 0.3055, 30.53),
    at(1.0, 298.0, 0.3629, 49.21),
    at(1.1, 298.0, 0.3809, 75.78),
    at(1.2, 298.0, 0.3531, 85.97),
    at(1.3, 298.0, 0.2891, 73.44),
    at(1.4, 298.0, 0.2089, 48.84),
    at(1.5, 298.0, 0.1333, 24.58),
    at(1.6, 298.0, 0.0751, 9.742),
];
const METHANE_TWO: [Set; 10] = [
    at(0.7, 298.0, 0.1495, 1.039),
    at(0.8, 298.0, 0.2272, 1.285),
    at(0.9, 298.0, 0.3055, 1.685),
    at(1.0, 298.0, 0.3629, 2.483),
    at(1.1, 298.0, 0.3809, 3.851),
    at(1.2, 298.0, 0.3531, 4.427),
    at(1.3, 298.0, 0.2891, 3.751),
    at(1.4, 298.0, 0.2089, 2.447),
    at(1.5, 298.0, 0.1333, 1.205),
    at(1.6, 298.0, 0.0751, 0.4703),
];
const PROPANE: [Set; 10] = [
    at(0.7, 298.0, 0.2071, 0.8628),
    at(0.8, 298.0, 0.2869, 1.332),
    at(0.9, 298.0, 0.3596, 1.977),
    at(1.0, 298.0, 0.4073, 2.709),
    at(1.1, 298.0, 0.4168, 3.135),
    at(1.2, 298.0, 0.3850, 2.974),
    at(1.3, 298.0, 0.3208, 2.299),
    at(1.4, 298.0, 0.2412, 1.447),
    at(1.5, 298.0, 0.1635, 0.7407),
    at(1.6, 298.0, 0.0999, 0.3083),
];
const HYDROGEN: [Set; 4] = [
    at(0.7, 373.0, 1.8600, 2.679),
    at(1.0, 300.0, 2.1500, 1.381),
    at(1.8, 300.0, 3.1000, 0.7364),
    at(3.0, 298.0, 2.1320, 0.8132),
];
const KEROSENE: [Set; 8] = [
    at(0.8, 450.0, 0.5345, 41.1),
    at(0.9, 450.0, 0.6182, 50.11),
    at(1.0, 450.0, 0.6700, 64.13),
    at(1.1, 450.0, 0.6826, 76.95),
    at(1.2, 450.0, 0.6534, 81.59),
    at(1.3, 450.0, 0.5848, 75.73),
    at(1.4, 450.0, 0.4837, 60.03),
    at(1.5, 450.0, 0.3619, 38.55),
];

/// Beside the states the factors are set to.
const METHANE_HOLDS: FlameRange = holds([0.625, 1.43], [290.0, 500.0], [1.0, 20.0], 0.25);
const PROPANE_HOLDS: FlameRange = holds([0.625, 1.43], [290.0, 500.0], [1.0, 1.5], 0.12);
const HYDROGEN_HOLDS: FlameRange = holds([0.33, 1.43], [290.0, 473.0], [1.0, 2.0], 0.18);
const KEROSENE_HOLDS: FlameRange = holds([0.667, 1.25], [400.0, 480.0], [0.25, 6.0], 0.11);

const fn holds(air_ratio: [f64; 2], warm: [f64; 2], atm: [f64; 2], off: f64) -> FlameRange {
    FlameRange {
        air_ratio,
        warm,
        pressure: [atm[0] * ATM, atm[1] * ATM],
        off,
    }
}

impl FlameRange {
    /// Does it hold for `feed`? A few parts in a hundred beside its ends count as
    /// inside; other air than that around us does not, nor heat given off.
    pub fn covers(&self, feed: &Feed, pressure: f64) -> bool {
        let inside = |v: f64, [low, high]: [f64; 2]| v > 0.98 * low && v < 1.02 * high;
        let warm = feed.mixed_temperature();
        feed.oxygen.is_none()
            && feed.lost == 0.0
            && inside(feed.air_ratio, self.air_ratio)
            && inside(pressure, self.pressure)
            && warm.is_ok_and(|t| inside(t, self.warm))
    }
}

/// Where the speed of [`super::front`] was held against measurements; `None` where it
/// has no rates.
pub fn flame_range(fuel: Fuel, steps: Steps) -> Option<FlameRange> {
    sets(fuel, steps)?;
    Some(match fuel {
        Fuel::Methane => METHANE_HOLDS,
        Fuel::Propane => PROPANE_HOLDS,
        Fuel::Hydrogen => HYDROGEN_HOLDS,
        Fuel::Kerosene => KEROSENE_HOLDS,
    })
}

fn sets(fuel: Fuel, steps: Steps) -> Option<&'static [Set]> {
    Some(match (fuel, steps) {
        (Fuel::Methane, Steps::One) => &METHANE_ONE,
        (Fuel::Methane, Steps::Two) => &METHANE_TWO,
        (Fuel::Propane, Steps::One) => &PROPANE,
        (Fuel::Hydrogen, Steps::One) => &HYDROGEN,
        (Fuel::Kerosene, Steps::One) => &KEROSENE,
        _ => return None,
    })
}

/// Between two sets; beside the first and the last those hold.
fn between(sets: &[Set], rich: f64, of: impl Fn(&Set) -> f64) -> f64 {
    let after = sets.partition_point(|s| s.0.rich <= rich);
    if after == 0 || after == sets.len() {
        return of(&sets[after.min(sets.len() - 1)]);
    }
    let (a, b) = (&sets[after - 1], &sets[after]);
    let part = (rich - a.0.rich) / (b.0.rich - a.0.rich);
    of(a) + part * (of(b) - of(a))
}

/// The steps before their factor.
fn steps_of(fuel: Fuel, steps: Steps) -> Option<Vec<Reaction>> {
    let one = |makes, speed| {
        Some(vec![Reaction {
            makes,
            speed,
            back: None,
        }])
    };
    match (fuel, steps) {
        (Fuel::Hydrogen, Steps::One) => one(
            vec![
                (Gas::Hydrogen, -1.0),
                (Gas::Oxygen, -0.5),
                (Gas::Steam, 1.0),
            ],
            Speed {
                energy: 17_614.0 * R,
                ..Speed::printed(1.8e13, 0.0, &[(Gas::Hydrogen, 1.0), (Gas::Oxygen, 0.5)])
            },
        ),
        (Fuel::Kerosene, Steps::One) => one(
            whole(Gas::Kerosene, 12.0, 23.0),
            Speed::printed(7.5e10, 41.0, &[(Gas::Kerosene, 0.1), (Gas::Oxygen, 1.6)]),
        ),
        _ => reactions(fuel, steps),
    }
}

/// The steps by which `fuel` burns in a flame that travels, by its share `rich` of what
/// the air burns wholly; `None` where nothing measured sets them.
pub fn travelling(fuel: Fuel, steps: Steps, rich: f64) -> Option<Vec<Reaction>> {
    let factor = between(sets(fuel, steps)?, rich, |s| s.1.ln()).exp();
    let mut out = steps_of(fuel, steps)?;
    // The first step takes the fuel apart; carbon monoxide burns as it does.
    out.first_mut()?.speed.factor *= factor;
    Some(out)
}

/// What the rates of a travelling flame were set to.
pub fn measured_flames(fuel: Fuel, steps: Steps) -> Vec<MeasuredFlame> {
    let all = sets(fuel, steps).unwrap_or_default();
    all.iter().map(|s| s.0).collect()
}
