// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sizings as blocks: from what a machine has to do to its measures, before
//! there is a shape to analyse (docs/design/design-loop.md, "Chains"). The
//! formulas are those of `kangal-turbo`; here they get the units of a graph and
//! names. Each machine is a description, so that another one is added here
//! and nowhere else.

mod gas_path;
mod stages;
mod wheels;

use super::quantities::travels;
use crate::units::Quantity;
use kangal_artisan::{Access, Call, Group, NodeDef, PortSpec, Value, ValueType};
use kangal_loop::Blocks;
use kangal_turbo::sizing::{Limit, SizingError, Warning};
use std::f64::consts::PI;

/// A number that goes in or comes out.
struct Num {
    name: &'static str,
    /// What it is on the wire, and how many of its units one SI unit is.
    quantity: Quantity,
    scale: f64,
    /// Of an input: the value without a wire; none: see `needed`.
    usual: Option<f64>,
    needed: bool,
    summary: &'static str,
}

const fn num(name: &'static str, unit: Unit, summary: &'static str) -> Num {
    Num {
        name,
        quantity: unit.0,
        scale: unit.1,
        usual: None,
        needed: true,
        summary,
    }
}

impl Num {
    const fn usual(self, v: f64) -> Num {
        Num {
            usual: Some(v),
            ..self
        }
    }

    const fn optional(self) -> Num {
        Num {
            needed: false,
            ..self
        }
    }
}

/// A quantity with so many of its units in one of the SI.
type Unit = (Quantity, f64);

const PLAIN: Unit = (Quantity::Real, 1.0);
const MM: Unit = (Quantity::Length, 1e3);
const DEGREES: Unit = (Quantity::Angle, 180.0 / PI);
const RPM: Unit = (Quantity::AngularVelocity, 30.0 / PI);
const KG_M3: Unit = (Quantity::Density, 1.0);
const WATT: Unit = (Quantity::Power, 1.0);
const KELVIN: Unit = (Quantity::Temperature, 1.0);
const NEWTON: Unit = (Quantity::Force, 1.0);
/// Pa: far below the unit stresses are given in.
const PASCAL: Unit = (Quantity::Real, 1.0);

/// What was read from the inputs, in SI units.
struct Asked(Vec<Option<f64>>);

impl Asked {
    /// Input `i`, which has a value whenever the block runs.
    fn at(&self, i: usize) -> f64 {
        self.0.get(i).copied().flatten().unwrap_or(f64::NAN)
    }

    fn maybe(&self, i: usize) -> Option<f64> {
        self.0.get(i).copied().flatten()
    }

    /// A number of blades.
    fn count(&self, i: usize) -> u32 {
        let v = self.at(i).round();
        if (0.0..1e6).contains(&v) {
            v as u32
        } else {
            0
        }
    }
}

/// What came out, in SI units and the order of the outputs.
struct Sized {
    values: Vec<Vec<f64>>,
    warnings: Vec<Warning>,
}

trait Machine {
    const ID: &'static str;
    const TITLE: &'static str;
    const SUMMARY: &'static str;
    const INPUTS: &'static [Num];
    const OUTPUTS: &'static [Num];
    fn size(asked: &Asked) -> Result<Sized, SizingError>;
}

pub(crate) fn add(blocks: &mut Blocks) {
    wheels::add(blocks);
    stages::add(blocks);
    gas_path::add(blocks);
}

/// What a machine takes and gives.
type Described = (&'static str, [&'static [Num]; 2]);

const fn described<M: Machine>() -> Described {
    (M::ID, [M::INPUTS, M::OUTPUTS])
}

/// In what the numbers on `port` of `block` are.
pub(crate) fn measures(block: &str, port: &str) -> Option<Quantity> {
    let all = (wheels::ALL.iter()).chain(stages::ALL).chain(gas_path::ALL);
    let (_, ports) = all.into_iter().find(|m| m.0 == block)?;
    let own = ports.iter().flat_map(|p| p.iter());
    own.into_iter().find(|n| n.name == port).map(|n| n.quantity)
}

fn add_machine<M: Machine>(blocks: &mut Blocks) {
    let input = |n: &Num| {
        let spec = PortSpec::new(n.name, ValueType::Number, Access::Item, n.summary);
        match (n.usual, n.needed) {
            (Some(v), _) => spec.default(Value::Number(v)),
            (None, true) => spec,
            (None, false) => spec.optional(),
        }
    };
    let output = |n: &Num| PortSpec::new(n.name, ValueType::Number, Access::List, n.summary);
    blocks.registry_mut().add(NodeDef {
        id: M::ID,
        title: M::TITLE,
        summary: M::SUMMARY,
        group: Group::Maths,
        inputs: M::INPUTS.iter().map(input).collect(),
        outputs: M::OUTPUTS.iter().map(output).collect(),
        options: Vec::new(),
        run: run::<M>,
    });
    for n in M::INPUTS {
        if let Some(what) = travels(n.quantity) {
            blocks.takes(M::ID, n.name, what);
        }
    }
    for n in M::OUTPUTS {
        if let Some(what) = travels(n.quantity) {
            blocks.gives(M::ID, n.name, what);
        }
    }
}

fn run<M: Machine>(c: &mut Call) -> Result<(), String> {
    let mut asked = Vec::with_capacity(M::INPUTS.len());
    for (i, n) in M::INPUTS.iter().enumerate() {
        asked.push(match c.list(i).is_empty() {
            true => None,
            false => Some(c.num(i)? / n.scale),
        });
    }
    let sized = M::size(&Asked(asked)).map_err(why)?;
    for w in &sized.warnings {
        c.warn(in_words(w));
    }
    for (i, (n, values)) in M::OUTPUTS.iter().zip(&sized.values).enumerate() {
        if values.iter().any(|v| !v.is_finite()) {
            return Err(format!("{} has no value for this duty", n.name));
        }
        let all = values.iter().map(|v| Value::Number(v * n.scale)).collect();
        c.set_list(i, all);
    }
    Ok(())
}

fn why(e: SizingError) -> String {
    match e {
        SizingError::BadInput(what) => format!("the {what} is outside its range"),
        SizingError::Choked => {
            "no passage lets this much flow through below the speed of sound".into()
        }
        SizingError::NoWork => "one stage cannot do this work with these choices".into(),
    }
}

fn in_words(w: &Warning) -> String {
    let what = match w.limit {
        Limit::TipSpeed => "the speed of the blade tips (m/s)",
        Limit::InletMach => "the Mach number at the inlet",
        Limit::OutletMach => "the Mach number at the outlet",
        Limit::Slowing => "how much the flow is slowed down",
        Limit::Diffusion => "the diffusion of the blades",
        Limit::Choking => "the narrowest passage",
        Limit::Loading => "the loading of the blades",
        Limit::HubReaction => "the reaction at the hub",
        Limit::BladePull => "the pull on the roots of the blades (MPa)",
        Limit::Width => "the width of the outlet",
        Limit::Eye => "the diameter of the eye",
        Limit::Cavitation => "the head above vapour pressure (m)",
        Limit::SpeedNumber => "the specific speed",
    };
    format!("{what} is {:.3}, the usual limit {:.3}", w.value, w.allowed)
}

#[cfg(test)]
mod tests;
