// SPDX-License-Identifier: AGPL-3.0-or-later
//! Simple calculations from textbooks (docs/design/hand-calculation.md), to
//! hold a computed result against. Each kind is one file with its formulas
//! as [`Formula`]s and is listed in [`KINDS`]; dialogs, reports and files
//! know a formula by its id only, so a new one needs nothing else.
//!
//! Lengths are in mm, forces in N, moments in N m, stresses in MPa, angles
//! in radians, speeds of turning in turns per minute, others in mm/s, masses in
//! kg, energies in J, densities in kg/m3, frequencies in Hz, stiffnesses in N/mm, stress
//! intensities in MPa·√m.

mod beam;
mod bent;
mod bolt;
pub mod chain;
mod column;
mod conductors;
mod contact;
mod crack;
mod cut;
mod cylinder;
mod film;
mod gap;
mod heat;
mod hole;
mod honeycomb;
mod housing;
mod liquids;
mod lug;
mod mass;
mod pipe;
mod plate;
mod punch;
mod rooms;
mod screws;
mod section;
mod shaft;
pub mod shared;
mod solder;
mod spinning;
mod waves;
mod welds;

pub use honeycomb::{Core, Honeycomb, THICKEST};

/// What a number measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Length,
    Area,
    Force,
    Moment,
    Stress,
    Angle,
    Speed,
    Velocity,
    Mass,
    Energy,
    Density,
    Frequency,
    Stiffness,
    /// MPa·√m.
    StressIntensity,
    /// K, absolute.
    Temperature,
    /// W/(m²·K).
    HeatTransfer,
    /// W.
    Power,
    Number,
}

/// Where a value can be proposed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proposed {
    /// The usual value stands until the user types one.
    Usual,
    Young,
    Poisson,
    Density,
    Yield,
    /// The fracture toughness of the material.
    Toughness,
    /// The longest edge of the box around the part, the middle one and the
    /// shortest.
    Longest,
    Middle,
    Shortest,
    /// The smallest and the largest diameter of its round faces.
    Bore,
    Outside,
    /// The load that acts: a force, a pressure, a speed.
    Force,
    Pressure,
    Speed,
    /// The mass of the part.
    Mass,
    /// Of the material: W/(m·K) and J/(kg·K).
    Conductivity,
    HeatCapacity,
}

/// How an input is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Value(Unit),
    /// One of these; its number is the value.
    Choice(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug)]
pub struct Input {
    /// As the file has it; never changes.
    pub id: &'static str,
    pub name: &'static str,
    pub typed: Typed,
    pub usual: f64,
    pub proposed: Proposed,
    /// Asked for only while the choice of this id is one of these.
    pub only: Option<(&'static str, &'static [usize])>,
    /// Zero is a value of it.
    pub zero: bool,
}

/// Which number of an analysis a result stands against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    VonMises,
    /// The largest and the smallest principal stress.
    FirstPrincipal,
    ThirdPrincipal,
    /// The largest shear stress, half the difference of these two.
    Shear,
    Displacement,
    FirstFrequency,
    /// The largest one along the front of a crack.
    StressIntensity,
    /// K.
    HighestTemperature,
    LowestTemperature,
    /// It is only shown.
    Nothing,
}

#[derive(Clone, Copy, Debug)]
pub struct Output {
    pub name: &'static str,
    pub unit: Unit,
    pub against: Against,
}

/// The values of the inputs, by their ids.
pub struct Given<'a> {
    formula: &'a Formula,
    values: &'a [f64],
}

impl Given<'_> {
    /// The value of input `id`; not a number when there is none.
    pub fn get(&self, id: &str) -> f64 {
        let at = self.formula.inputs.iter().position(|i| i.id == id);
        let value = at.and_then(|i| self.values.get(i));
        value.copied().unwrap_or(f64::NAN)
    }

    pub fn choice(&self, id: &str) -> usize {
        self.get(id).max(0.0) as usize
    }
}

pub struct Formula {
    /// As the file has it; never changes.
    pub id: &'static str,
    pub name: &'static str,
    /// The formulas as they are read.
    pub written: &'static str,
    /// The book and the place in it.
    pub source: &'static str,
    /// What it takes for granted.
    pub assumes: &'static [&'static str],
    pub inputs: &'static [Input],
    pub outputs: &'static [Output],
    /// So far a computed value may well be from it, in percent.
    pub usual_difference: f64,
    /// A number for each output.
    pub compute: fn(&Given) -> Vec<f64>,
    /// Which of the assumptions these values break, in words.
    pub broken: fn(&Given) -> Vec<&'static str>,
}

/// The kinds, in the order they are offered.
const KINDS: &[&[Formula]] = &[
    beam::FORMULAS,
    shaft::FORMULAS,
    plate::FORMULAS,
    hole::FORMULAS,
    cylinder::FORMULAS,
    pipe::FORMULAS,
    spinning::FORMULAS,
    bolt::FORMULAS,
    screws::FORMULAS,
    welds::FORMULAS,
    bent::FORMULAS,
    lug::FORMULAS,
    column::FORMULAS,
    contact::FORMULAS,
    crack::FORMULAS,
    mass::FORMULAS,
    punch::FORMULAS,
    housing::FORMULAS,
    solder::FORMULAS,
    conductors::FORMULAS,
    gap::FORMULAS,
    heat::FORMULAS,
    liquids::FORMULAS,
    waves::FORMULAS,
    rooms::FORMULAS,
    film::FORMULAS,
    cut::FORMULAS,
];

/// All formulas.
pub fn all() -> impl Iterator<Item = &'static Formula> {
    KINDS.iter().flat_map(|k| k.iter())
}

pub fn formula(id: &str) -> Option<&'static Formula> {
    all().find(|f| f.id == id)
}

impl Formula {
    pub fn usual(&self) -> Vec<f64> {
        self.inputs.iter().map(|i| i.usual).collect()
    }

    /// Is input `i` asked for with `values`?
    pub fn asks(&self, i: usize, values: &[f64]) -> bool {
        let Some((choice, of)) = self.inputs[i].only else {
            return true;
        };
        of.contains(&self.given(values).choice(choice))
    }

    fn given<'a>(&'a self, values: &'a [f64]) -> Given<'a> {
        Given {
            formula: self,
            values,
        }
    }

    /// The first input whose value cannot be used.
    pub fn unusable(&self, values: &[f64]) -> Option<&Input> {
        let bad = |(i, input): &(usize, &Input)| {
            let v = values.get(*i).copied().unwrap_or(f64::NAN);
            let fits = match input.typed {
                Typed::Choice(of) => v >= 0.0 && (v as usize) < of.len(),
                Typed::Value(_) => v > 0.0 || (input.zero && v == 0.0),
            };
            self.asks(*i, values) && !(fits && v.is_finite())
        };
        self.inputs.iter().enumerate().find(bad).map(|(_, i)| i)
    }

    /// A number for each output; `None` when the values make no case of it.
    pub fn solve(&self, values: &[f64]) -> Option<Vec<f64>> {
        if self.unusable(values).is_some() {
            return None;
        }
        let out = (self.compute)(&self.given(values));
        let sound = out.len() == self.outputs.len() && out.iter().all(|v| v.is_finite());
        sound.then_some(out)
    }

    /// The assumptions `values` break.
    pub fn doubts(&self, values: &[f64]) -> Vec<&'static str> {
        (self.broken)(&self.given(values))
    }
}

const fn value(
    id: &'static str,
    name: &'static str,
    unit: Unit,
    usual: f64,
    from: Proposed,
) -> Input {
    Input {
        id,
        name,
        typed: Typed::Value(unit),
        usual,
        proposed: from,
        only: None,
        zero: false,
    }
}

const fn choice(id: &'static str, name: &'static str, of: &'static [&'static str]) -> Input {
    Input {
        id,
        name,
        typed: Typed::Choice(of),
        usual: 0.0,
        proposed: Proposed::Usual,
        only: None,
        zero: true,
    }
}

impl Input {
    const fn only(mut self, choice: &'static str, of: &'static [usize]) -> Input {
        self.only = Some((choice, of));
        self
    }

    const fn or_zero(mut self) -> Input {
        self.zero = true;
        self
    }
}

const fn output(name: &'static str, unit: Unit, against: Against) -> Output {
    Output {
        name,
        unit,
        against,
    }
}

const YOUNG: Input = value(
    "young",
    "Young's modulus",
    Unit::Stress,
    210_000.0,
    Proposed::Young,
);
const POISSON: Input = value(
    "poisson",
    "Poisson's ratio",
    Unit::Number,
    0.3,
    Proposed::Poisson,
);
const DENSITY: Input = value(
    "density",
    "Density",
    Unit::Density,
    7850.0,
    Proposed::Density,
);

/// kg/m3 in the unit that goes with N, mm and MPa: t/mm3.
const TONNES: f64 = 1e-12;

/// The words of the conditions that are broken.
fn doubts(all: &[(bool, &'static str)]) -> Vec<&'static str> {
    all.iter().filter(|d| d.0).map(|d| d.1).collect()
}

#[cfg(test)]
mod tests;
